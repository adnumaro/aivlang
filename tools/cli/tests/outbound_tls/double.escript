#!/usr/bin/env escript
%% A local HTTPS provider that misbehaves on request. Each path of the honest
%% listener selects one reply. The others present a certificate or a transport
%% that a verifying client must refuse. All keys and names are disposable.
%% /v1/charges remembers each charge by its idempotency key. The order name
%% selects what happens to the reply.
%% stdin: "report" prints what arrived. "sign AGE JSON" prints a signed event.
%% EOF stops the provider.
-mode(compile).
-include_lib("public_key/include/public_key.hrl").

main([CaFile, Secret]) -> main([CaFile, Secret, ""]);
main([CaFile, Secret, Webhook]) ->
    ok = logger:set_primary_config(level, none),
    {ok, _} = application:ensure_all_started(ssl),
    ets:new(seen, [named_table, public]),
    ets:new(charges, [named_table, public]),
    {{Year, _, _}, _} = calendar:universal_time(),
    Valid = {{Year - 1, 1, 1}, {Year + 5, 1, 1}},
    Past = {{Year - 3, 1, 1}, {Year - 2, 1, 1}},
    {Honest, Root} = identity("localhost", Valid),
    {WrongName, WrongRoot} = identity("other.example.test", Valid),
    {Expired, ExpiredRoot} = identity("localhost", Past),
    {Untrusted, _} = identity("localhost", Valid),
    ok = file:write_file(CaFile, public_key:pem_encode(
        [{'Certificate', Der, not_encrypted} || Der <- Root ++ WrongRoot ++ ExpiredRoot])),
    Ports = #{
        honest => tls(honest, Honest, list_to_binary(Secret)),
        wrong_name => tls(wrong_name, WrongName, <<>>),
        expired => tls(expired, Expired, <<>>),
        untrusted => tls(untrusted, Untrusted, <<>>),
        plain => tcp(plain, fun(S) -> gen_tcp:send(S, "HTTP/1.1 200 OK\r\n\r\n{}") end),
        %% No refused destination may even open a socket here.
        refused => tcp(refused, fun(_) -> ok end),
        silent => tcp(silent, fun(S) -> gen_tcp:recv(S, 0, 60000), timer:sleep(60000) end)
    },
    print(Ports),
    control(Webhook).

control(Webhook) ->
    case io:get_line("") of
        "report\n" -> print(maps:from_list(ets:tab2list(seen))), control(Webhook);
        "sign " ++ Rest ->
            [Age, Json] = string:split(string:trim(Rest), " "),
            Body = unicode:characters_to_binary(Json),
            Time = integer_to_binary(erlang:system_time(second) - list_to_integer(Age)),
            Mac = binary:encode_hex(crypto:mac(hmac, sha256, Webhook, [Time, $., Body]), lowercase),
            print(#{signature => <<"t=", Time/binary, ",v1=", Mac/binary>>, body => Body}),
            control(Webhook);
        _ -> halt(0)
    end.

print(Term) -> io:put_chars([json:encode(Term), "\n"]).

identity(Name, Validity) ->
    Key = {key, {namedCurve, secp256r1}}, Sign = {digest, sha256},
    Names = #'Extension'{extnID = ?'id-ce-subjectAltName', critical = false,
                         extnValue = [{dNSName, Name}]},
    #{server_config := Server, client_config := Client} = public_key:pkix_test_data(#{
        server_chain => #{root => [Key, Sign], intermediates => [],
                          peer => [Key, Sign, {validity, Validity}, {extensions, [Names]}]},
        client_chain => #{root => [Key, Sign], intermediates => [], peer => [Key, Sign]}}),
    {Server, proplists:get_value(cacerts, Client)}.

count(Key) -> ets:update_counter(seen, Key, 1, {Key, 0}).

tls(Name, Identity, Secret) ->
    {ok, L} = ssl:listen(0, [{ip, {127, 0, 0, 1}}, {reuseaddr, true}, {active, false}, binary,
                             {packet, http_bin}, {backlog, 128}, {log_level, none} | Identity]),
    {ok, {_, Port}} = ssl:sockname(L),
    %% Slow replies hold an acceptor. Keep more of them than concurrent cases.
    [spawn_link(fun() -> tls_accept(Name, L, Secret) end) || _ <- lists:seq(1, 64)],
    Port.

tls_accept(Name, L, Secret) ->
    {ok, S} = ssl:transport_accept(L),
    count(<<(atom_to_binary(Name))/binary, " connections">>),
    case ssl:handshake(S, 10000) of
        {ok, Tls} ->
            %% The client may close first. That ends one connection only.
            try serve(Name, Tls, Secret) catch _:_ -> count(<<"provider errors">>) end,
            ssl:close(Tls);
        _ -> ok
    end,
    tls_accept(Name, L, Secret).

tcp(Name, Reply) ->
    {ok, L} = gen_tcp:listen(0, [{ip, {127, 0, 0, 1}}, {active, false}, binary]),
    {ok, Port} = inet:port(L),
    spawn_link(fun() -> tcp_accept(Name, L, Reply) end),
    Port.

tcp_accept(Name, L, Reply) ->
    {ok, S} = gen_tcp:accept(L),
    count(<<(atom_to_binary(Name))/binary, " connections">>),
    Pid = spawn(fun() -> receive go -> Reply(S), gen_tcp:close(S) end end),
    ok = gen_tcp:controlling_process(S, Pid),
    Pid ! go,
    tcp_accept(Name, L, Reply).

serve(Name, S, Secret) ->
    {ok, {http_request, Method, {abs_path, Path}, {1, 1}}} = ssl:recv(S, 0, 10000),
    Headers = headers(S, #{}),
    Body = case Headers of
        #{<<"content-length">> := N} when N =/= <<"0">> ->
            ok = ssl:setopts(S, [{packet, raw}]),
            {ok, Bytes} = ssl:recv(S, binary_to_integer(N), 10000),
            Bytes;
        _ -> <<>>
    end,
    count(<<(atom_to_binary(Name))/binary, " requests">>),
    count(<<(verb(Method))/binary, " ", Path/binary>>),
    maps:get(<<"authorization">>, Headers, none) =:= <<"Bearer ", Secret/binary>>
        andalso count(<<"authorized">>),
    Body =:= <<>> orelse ets:insert(seen, {<<"body ", Path/binary>>, Body}),
    Key = maps:get(<<"idempotency-key">>, Headers, none),
    Key =:= none orelse ets:insert(seen, {<<"key ", Path/binary>>, Key}),
    provide(Path, Key, Body, S, Secret).

provide(<<"/v1/charges">>, Key, Body, S, _) ->
    #{<<"order">> := Order} = Fields = json:decode(Body),
    count(<<"attempts ", Order/binary>>),
    case binary:split(Order, <<"-">>) of
        [<<"declined">> | _] -> head(S, "402 Payment Required", "Content-Length: 0\r\n");
        %% The request arrives and nothing is charged. No reply says so.
        [<<"unrecorded">> | _] -> ok;
        [Case | _] ->
            Status = case Case of <<"broke">> -> <<"failed">>; _ -> <<"paid">> end,
            New = Fields#{id => <<"ch_", Order/binary>>, status => Status},
            ets:insert_new(charges, {Key, New}) andalso count(<<"charged ", Order/binary>>),
            [{_, Charge}] = ets:lookup(charges, Key),
            case Case of
                <<"lost">> -> ok;
                <<"broke">> -> ok;
                <<"held">> -> ssl:recv(S, 0, 30000);
                _ -> json(S, iolist_to_binary(json:encode(Charge)))
            end
    end;
provide(<<"/v1/charges/", Quoted/binary>>, _, _, S, _) ->
    case ets:lookup(charges, uri_string:percent_decode(Quoted)) of
        [{_, Charge}] -> json(S, iolist_to_binary(json:encode(Charge)));
        [] -> head(S, "404 Not Found", "Content-Length: 0\r\n")
    end;
provide(Path, _, _, S, Secret) ->
    reply(lists:last(binary:split(Path, <<"/">>, [global])), S, Secret).

verb(Method) when is_atom(Method) -> atom_to_binary(Method);
verb(Method) -> Method.

headers(S, Seen) ->
    case ssl:recv(S, 0, 10000) of
        {ok, http_eoh} -> Seen;
        {ok, {http_header, _, _, Name, Value}} -> headers(S, Seen#{string:lowercase(Name) => Value})
    end.

-define(GOOD, <<"{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"internal\":\"dropped\"}">>).

reply(<<"ok">>, S, _) -> json(S, ?GOOD);
reply(<<"spaced%20%2F%3Fkey">>, S, _) -> json(S, ?GOOD);
reply(<<"early">>, S, _) ->
    ssl:send(S, "HTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\n"), json(S, ?GOOD);
reply(<<"chunked">>, S, _) ->
    <<A:20/binary, B/binary>> = ?GOOD,
    head(S, "200 OK", "Transfer-Encoding: chunked\r\n"),
    ssl:send(S, [chunk(A), chunk(B), "0\r\n\r\n"]);
reply(<<"until_close">>, S, _) -> head(S, "200 OK", ""), ssl:send(S, ?GOOD);
reply(<<"redirect">>, S, _) -> head(S, "302 Found", "Location: /v1/redirected\r\nContent-Length: 0\r\n");
reply(<<"moved">>, S, _) -> head(S, "307 Temporary Redirect", "Location: /v1/redirected\r\nContent-Length: 0\r\n");
reply(<<"declined">>, S, _) -> head(S, "402 Payment Required", "Content-Length: 0\r\n");
reply(<<"missing">>, S, _) -> head(S, "404 Not Found", "Content-Length: 0\r\n");
reply(<<"broken">>, S, _) -> head(S, "503 Service Unavailable", "Content-Length: 0\r\n");
reply(<<"slow">>, S, _) -> ssl:recv(S, 0, 30000);
reply(<<"drip">>, S, _) ->
    head(S, "200 OK", "Content-Length: 4000\r\n"),
    drip(S, 200);
reply(<<"drop">>, _, _) -> ok;
reply(<<"truncated">>, S, _) -> head(S, "200 OK", "Content-Length: 400\r\n"), ssl:send(S, ?GOOD);
reply(<<"large">>, S, _) -> head(S, "200 OK", "Content-Length: 4097\r\n"), ssl:recv(S, 0, 30000);
reply(<<"large_chunked">>, S, _) ->
    head(S, "200 OK", "Transfer-Encoding: chunked\r\n"),
    Piece = chunk(binary:copy(<<" ">>, 1024)),
    ssl:send(S, [Piece, Piece, Piece, Piece, chunk(?GOOD), "0\r\n\r\n"]);
reply(<<"large_close">>, S, _) ->
    head(S, "200 OK", ""), ssl:send(S, [?GOOD, binary:copy(<<" ">>, 8192)]);
reply(<<"both_lengths">>, S, _) ->
    head(S, "200 OK", ["Content-Length: ", integer_to_list(byte_size(?GOOD)),
                       "\r\nTransfer-Encoding: chunked\r\n"]),
    ssl:send(S, [chunk(?GOOD), "0\r\n\r\n"]);
reply(<<"two_lengths">>, S, _) ->
    head(S, "200 OK", ["Content-Length: ", integer_to_list(byte_size(?GOOD)),
                       "\r\nContent-Length: 2\r\n"]),
    ssl:send(S, ?GOOD);
reply(<<"many_headers">>, S, _) ->
    head(S, "200 OK", [["X-", integer_to_list(N), ": a\r\n"] || N <- lists:seq(1, 80)]),
    ssl:send(S, ?GOOD);
reply(<<"not_json">>, S, _) -> json(S, <<"<html></html>">>);
reply(<<"trailing">>, S, _) -> json(S, <<(?GOOD)/binary, "{}">>);
reply(<<"wrong_type">>, S, _) -> json(S, <<"{\"id\":7,\"status\":\"paid\",\"amount\":1200}">>);
reply(<<"absent_field">>, S, _) -> json(S, <<"{\"id\":\"ch_1\",\"status\":\"paid\"}">>);
reply(<<"repeated_field">>, S, _) ->
    json(S, <<"{\"id\":\"ch_1\",\"id\":\"ch_2\",\"status\":\"paid\",\"amount\":1200}">>);
%% A provider can reflect the credential. It must not reach the program.
reply(<<"reflect">>, S, Secret) -> json(S, reflected(Secret));
reply(<<"reflect_escaped">>, S, Secret) ->
    json(S, reflected([io_lib:format("\\u~4.16.0b", [C]) || <<C>> <= Secret]));
reply(<<"reflect_undeclared">>, S, Secret) ->
    json(S, iolist_to_binary(["{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"debug\":\"", Secret, "\"}"]));
reply(_, S, _) -> head(S, "404 Not Found", "Content-Length: 0\r\n").

reflected(Text) ->
    iolist_to_binary(["{\"id\":\"token ", Text, "\",\"status\":\"paid\",\"amount\":1200}"]).

drip(_, 0) -> ok;
drip(S, N) ->
    timer:sleep(100),
    case ssl:send(S, " ") of ok -> drip(S, N - 1); _ -> ok end.

chunk(Bytes) -> [integer_to_list(byte_size(Bytes), 16), "\r\n", Bytes, "\r\n"].

json(S, Body) ->
    head(S, "200 OK", ["Content-Type: application/json\r\nContent-Length: ",
                       integer_to_list(byte_size(Body)), "\r\n"]),
    ssl:send(S, Body).

head(S, Status, Lines) -> ssl:send(S, ["HTTP/1.1 ", Status, "\r\n", Lines, "\r\n"]).
