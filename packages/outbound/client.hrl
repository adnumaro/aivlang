%% Restricted HTTPS client. The Kit generates one plan and one exported
%% function per approved call. No function accepts a host, method or credential,
%% so an Aiv value can only fill the declared inputs of an approved template.

%% The caller holds the clock and the right to send. Without its permit no
%% application byte leaves this host, so a failure before the permit is known
%% to have had no effect. Nothing here ever repeats a request.
out_call(#{timeout := Timeout} = Plan, Args) ->
    ok = logger:set_primary_config(level, none),
    Limit = erlang:monotonic_time(millisecond) + Timeout,
    Caller = self(),
    Ref = make_ref(),
    {Pid, Monitor} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        exit({Ref, out_exchange(Plan, Args, fun() ->
            Caller ! {Ref, ready},
            receive {Ref, send} -> ok end
        end)})
    end, [monitor]),
    Result = out_wait(Ref, Pid, Monitor, Limit, unreachable),
    receive {Ref, ready} -> ok after 0 -> ok end,
    Result.

out_wait(Ref, Pid, Monitor, Limit, Late) ->
    receive
        {Ref, ready} ->
            Pid ! {Ref, send},
            out_wait(Ref, Pid, Monitor, Limit, timeout);
        {'DOWN', Monitor, process, Pid, Reason} -> out_result(Ref, Reason, invalid)
    after max(0, Limit - erlang:monotonic_time(millisecond)) ->
        exit(Pid, kill),
        receive {'DOWN', Monitor, process, Pid, Reason} -> out_result(Ref, Reason, Late) end
    end.

out_result(Ref, {Ref, Result}, _) -> Result;
out_result(_, _, Failure) -> {error, Failure}.

%% Before the permit an unexpected error is a refusal. After it, the request
%% may have arrived, even if this host could not read any reply.
out_exchange(Plan, Args, Permit) ->
    try out_open(Plan, Args) of
        {Socket, Request, Secret} ->
            ok = Permit(),
            try {ok, out_reply(Plan, Socket, Request, Secret)}
            catch throw:Failure -> {error, Failure}; _:_ -> {error, invalid} end
    catch throw:Failure -> {error, Failure}; _:_ -> {error, denied} end.

out_open(#{host := Host, port := Port, loopback := Loopback} = Plan, Args) ->
    Secret = out_secret(maps:get(secret, Plan)),
    Request = out_request(Plan, list_to_tuple(Args), Secret),
    {ok, _} = application:ensure_all_started(ssl),
    Options = [
        binary, {active, false}, {packet, http_bin}, {packet_size, 8192},
        {verify, verify_peer}, {cacerts, out_roots(os:getenv("AIV_OUTBOUND_CA_FILE"))},
        {server_name_indication, Host},
        {customize_hostname_check,
         [{match_fun, public_key:pkix_verify_hostname_match_fun(https)}]},
        {versions, ['tlsv1.3', 'tlsv1.2']}, {reuse_sessions, false}, {log_level, none}
    ],
    %% Connect to the address that was checked. A second lookup could differ.
    case ssl:connect(out_address(Host, Loopback), Port, Options, infinity) of
        {ok, Socket} -> {Socket, Request, Secret};
        {error, {tls_alert, _}} -> throw(tls);
        {error, _} -> throw(unreachable)
    end.

%% The system roots, or only the roots in an operator-controlled PEM file.
out_roots(false) -> [_ | _] = public_key:cacerts_get();
out_roots(Path) ->
    absolute = filename:pathtype(Path),
    {ok, Pem} = file:read_file(Path),
    [_ | _] = [Der || {'Certificate', Der, not_encrypted} <- public_key:pem_decode(Pem)].

%% One private answer refuses the name, even beside a public one.
%% shortcut: IPv4 only, add AAAA with its own ranges when a destination needs it.
out_address(Host, Loopback) ->
    case inet:getaddrs(Host, inet) of
        {ok, [First | _] = All} ->
            case lists:all(fun(Address) -> out_allowed(Address, Loopback) end, All) of
                true -> First;
                false -> throw(denied)
            end;
        {error, _} -> throw(unreachable)
    end.

%% A test destination reaches loopback and nothing else.
out_allowed({127, _, _, _}, Loopback) -> Loopback;
out_allowed(Address, Loopback) -> not Loopback andalso out_public(Address).

%% IANA IPv4 special-purpose registry. Cloud metadata uses link-local addresses.
out_public({0, _, _, _}) -> false;
out_public({10, _, _, _}) -> false;
out_public({100, B, _, _}) when B >= 64, B =< 127 -> false;
out_public({169, 254, _, _}) -> false;
out_public({172, B, _, _}) when B >= 16, B =< 31 -> false;
out_public({192, 0, C, _}) when C =:= 0; C =:= 2 -> false;
out_public({192, 88, 99, _}) -> false;
out_public({192, 168, _, _}) -> false;
out_public({198, B, _, _}) when B =:= 18; B =:= 19 -> false;
out_public({198, 51, 100, _}) -> false;
out_public({203, 0, 113, _}) -> false;
out_public({A, _, _, _}) -> A < 224.

%% Exclude the characters that JSON escapes, so a reflected credential keeps
%% its spelling when the reply is decoded.
out_secret(none) -> none;
out_secret(Env) ->
    Secret = list_to_binary(os:getenv(Env)),
    match = re:run(Secret, <<"\\A[!#-\\[\\]-~]{8,4096}\\z">>, [{capture, none}]),
    Secret.

out_request(#{host := Host, port := Port, method := Method, path := Path,
              headers := Headers, body := Body}, Values, Secret) ->
    Authority = case Port of 443 -> Host; _ -> [Host, $:, integer_to_list(Port)] end,
    Json = case Body of
        [] -> <<>>;
        _ ->
            Fields = [{Key, element(I, Values)} || {Key, I} <- Body],
            iolist_to_binary(json:encode_key_value_list(Fields, fun json:encode_value/2))
    end,
    true = byte_size(Json) =< 1048576,
    [Method, " ", [out_piece(Piece, Values) || Piece <- Path], " HTTP/1.1\r\nHost: ", Authority,
     "\r\nConnection: close\r\nAccept: application/json\r\n",
     case Secret of none -> []; _ -> ["Authorization: Bearer ", Secret, "\r\n"] end,
     [[Name, ": ", out_header(element(I, Values)), "\r\n"] || {Name, I} <- Headers],
     case Json of
         <<>> when Method =:= "GET"; Method =:= "DELETE" -> [];
         <<>> -> "Content-Length: 0\r\n";
         _ -> ["Content-Type: application/json\r\nContent-Length: ",
               integer_to_list(byte_size(Json)), "\r\n"]
     end, "\r\n", Json].

out_piece(I, Values) when is_integer(I) ->
    Value = element(I, Values),
    true = Value =/= <<>> andalso byte_size(Value) =< 256,
    false = Value =:= <<".">> orelse Value =:= <<"..">>,
    uri_string:quote(Value);
out_piece(Text, _) -> Text.

out_header(Value) ->
    match = re:run(Value, <<"\\A[!-~]([ -~]{0,254}[!-~])?\\z">>, [{capture, none}]),
    Value.

out_reply(#{max := Max, reply := Reply}, Socket, Request, Secret) ->
    ok = ssl:send(Socket, Request),
    {Status, Headers} = out_head(Socket, 64),
    %% A redirect is a status like any other. Its location is never read.
    Status >= 200 andalso Status < 300 orelse throw({status, Status}),
    out_project(out_body(Socket, Headers, Max), Reply, Secret).

%% Interim replies share one budget of header lines with the final one.
out_head(Socket, Lines) ->
    {ok, {http_response, {1, _}, Status, _}} = ssl:recv(Socket, 0),
    {Headers, Left} = out_headers(Socket, Lines, []),
    case Status of
        101 -> throw(invalid);
        _ when Status >= 100, Status < 200 -> out_head(Socket, Left);
        _ -> {Status, Headers}
    end.

out_headers(Socket, Lines, Seen) when Lines > 0 ->
    case ssl:recv(Socket, 0) of
        {ok, http_eoh} -> {Seen, Lines - 1};
        {ok, {http_header, _, _, Name, Value}} ->
            out_headers(Socket, Lines - 1, [{string:lowercase(Name), Value} | Seen])
    end.

%% Exactly one framing. Two answers about the length are an invalid reply.
out_body(Socket, Headers, Max) ->
    Find = fun(Name) -> [Value || {Key, Value} <- Headers, Key =:= Name] end,
    case {Find(<<"transfer-encoding">>), Find(<<"content-length">>)} of
        {[], []} ->
            ok = ssl:setopts(Socket, [{packet, raw}]),
            out_rest(Socket, Max, <<>>);
        {[], [Digits]} ->
            match = re:run(Digits, <<"\\A[0-9]{1,15}\\z">>, [{capture, none}]),
            ok = ssl:setopts(Socket, [{packet, raw}]),
            out_take(Socket, out_fits(binary_to_integer(Digits), Max));
        {[Coding], []} ->
            <<"chunked">> = string:lowercase(Coding),
            out_chunks(Socket, Max, <<>>)
    end.

out_fits(Size, Max) when Size =< Max -> Size;
out_fits(_, _) -> throw(too_large).

out_take(_, 0) -> <<>>;
out_take(Socket, Size) ->
    {ok, Bytes} = ssl:recv(Socket, Size),
    Bytes.

out_rest(Socket, Max, Seen) ->
    _ = out_fits(byte_size(Seen), Max),
    case ssl:recv(Socket, 0) of
        {ok, Bytes} -> out_rest(Socket, Max, <<Seen/binary, Bytes/binary>>);
        {error, closed} -> Seen
    end.

out_chunks(Socket, Max, Seen) ->
    ok = ssl:setopts(Socket, [{packet, line}]),
    {ok, Line} = ssl:recv(Socket, 0),
    {match, [Hex]} = re:run(Line, <<"\\A([0-9A-Fa-f]{1,8})(?:;[^\\r\\n]*)?\\r\\n\\z">>,
                            [{capture, all_but_first, binary}]),
    case binary_to_integer(Hex, 16) of
        0 -> Seen;
        Size ->
            _ = out_fits(byte_size(Seen) + Size, Max),
            ok = ssl:setopts(Socket, [{packet, raw}]),
            <<Bytes:Size/binary, "\r\n">> = out_take(Socket, Size + 2),
            out_chunks(Socket, Max, <<Seen/binary, Bytes/binary>>)
    end.

%% Only declared fields cross into Aiv. Undeclared ones are dropped here.
out_project(Body, {Tag, Fields}, Secret) ->
    {Json, _, Rest} = json:decode(Body, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun(Key, Value, Acc) -> false = is_map_key(Key, Acc), Acc#{Key => Value} end,
        object_finish => fun(Object, Outer) -> {Object, Outer} end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    list_to_tuple([Tag | [out_field(Type, maps:get(Key, Json), Secret) || {Key, Type} <- Fields]]).

out_field(int, Value, _) when is_integer(Value) -> Value;
out_field(bool, Value, _) when is_boolean(Value) -> Value;
out_field(string, Value, Secret) when is_binary(Value) ->
    true = Secret =:= none orelse binary:match(Value, Secret) =:= nomatch,
    Value.
