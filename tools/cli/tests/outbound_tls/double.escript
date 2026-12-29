#!/usr/bin/env escript
%% A local HTTPS provider that misbehaves on request. Each path of the honest
%% listener selects one reply. The others present a certificate or a transport
%% that a verifying client must refuse. All keys and names are disposable.
%% /v1/charges is shaped like a payment gateway. It reads a form, requires a
%% version header, remembers each charge by its idempotency key and answers
%% with nested JSON. The order name selects what happens to the reply.
%% stdin: "report" prints what arrived. "open" lets the gated replies go. EOF
%% stops the provider.
-mode(compile).
-include_lib("public_key/include/public_key.hrl").

main([CaFile, Secret]) ->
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
    control().

control() ->
    case io:get_line("") of
        "report\n" -> print(maps:from_list(ets:tab2list(seen))), control();
        "open\n" -> ets:insert(charges, {gate, open}), control();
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
    [Plain | _] = binary:split(Path, <<"?">>),
    ets:insert(seen, {<<"bearer ", Plain/binary>>, maps:get(<<"authorization">>, Headers, none)}),
    Body =:= <<>> orelse ets:insert(seen, {<<"body ", Path/binary>>, Body}),
    Key = maps:get(<<"idempotency-key">>, Headers, none),
    Key =:= none orelse ets:insert(seen, {<<"key ", Path/binary>>, Key}),
    provide(binary:split(Path, <<"?">>), Key, Headers, Body, S, Secret).

%% A small JSON shop for the console example.
provide([<<"/v1/orders">>], Key, _, Body, S, _) ->
    #{<<"units">> := Units} = json:decode(Body),
    New = #{id => <<"ord-", Key/binary>>, status => accepted, units => Units},
    ets:insert_new(charges, {Key, New}),
    [{_, Order}] = ets:lookup(charges, Key),
    json(S, encode(Order));
provide([<<"/v1/orders/", Key/binary>>], _, _, _, S, _) ->
    [{_, Order}] = ets:lookup(charges, Key),
    json(S, encode(Order));
%% Without the agreed version the shapes below are not promised.
provide([<<"/v1/charges">> | _], _, Headers, _, S, _)
  when map_get(<<"gateway-version">>, Headers) =/= <<"2026-11-01">> ->
    problem(S, "400 Bad Request", <<"invalid_request_error">>, <<"version_missing">>);
provide([<<"/v1/charges">>], Key, #{<<"content-type">> := <<"application/x-www-form-urlencoded">>}, Body, S, Secret) ->
    #{<<"amount">> := Amount, <<"currency">> := Currency, <<"metadata[order]">> := Order,
      <<"metadata[delivery]">> := Key} = maps:from_list(uri_string:dissect_query(Body)),
    count(<<"attempts ", Order/binary>>),
    ets:insert(seen, {<<"ticket ", Order/binary>>, Key}),
    [Case | _] = binary:split(Order, <<"-">>),
    case Case of
        <<"declined">> -> problem(S, "402 Payment Required", <<"card_error">>, <<"card_declined">>);
        %% The request arrives and nothing is charged. No reply says so.
        <<"unrecorded">> -> ok;
        %% The service fails before charging, with a status nobody declared.
        <<"outage">> -> head(S, "503 Service Unavailable", "Content-Length: 0\r\n");
        _ ->
            Status = case Case of <<"broke">> -> failed; <<"slow">> -> processing; _ -> succeeded end,
            New = maps:merge(source(Case), #{
                id => <<"ch_", Order/binary>>, object => charge, status => Status,
                amount => binary_to_integer(Amount), currency => Currency,
                metadata => #{order => Order, delivery => Key}, livemode => false}),
            ets:insert_new(charges, {Key, New}) andalso count(<<"charged ", Order/binary>>),
            [{_, Charge}] = ets:lookup(charges, Key),
            case Case of
                <<"lost">> -> ok;
                <<"broke">> -> ok;
                <<"held">> -> ssl:recv(S, 0, 30000);
                %% It charges and says so in a way that nobody declared.
                <<"garbled">> -> json(S, encode(Charge#{status := mystery, note => <<Order/binary, "/call">>}));
                %% The call says that it was declined, and a lookup finds the charge.
                <<"denied">> -> problem(S, "402 Payment Required", <<"card_error">>, <<"card_declined">>);
                %% The connection ends in the middle of the body.
                <<"cut">> -> cut(S);
                %% The test chose every byte of the body.
                <<"raw">> -> json(S, binary:decode_hex(lists:last(binary:split(Order, <<"-">>))));
                %% It repeats the credential in such a reply, plainly or escaped.
                <<"leaky">> -> json(S, encode(#{note => Secret}));
                <<"leaking">> ->
                    <<First, Rest/binary>> = Secret,
                    json(S, iolist_to_binary(io_lib:format("{\"note\":\"\\u~4.16.0b~s\"}", [First, Rest])));
                <<"slow">> ->
                    json(S, encode(Charge)),
                    ets:insert(charges, {Key, Charge#{status := succeeded}});
                _ -> json(S, encode(Charge))
            end
    end;
provide([<<"/v1/charges">>, Query], _, _, _, S, _) ->
    [{<<"delivery">>, Key}] = uri_string:dissect_query(Query),
    count(<<"lookups">>),
    Found = [Charge || {_, Charge} <- ets:lookup(charges, Key)],
    [count(<<"found ", Order/binary>>) || #{metadata := #{order := Order}} <- Found],
    %% One case answers the lookup with another charge than the call.
    Unread = [Order || #{metadata := #{order := <<"garbled", _/binary>> = Order}} <- Found],
    Cut = [Order || #{metadata := #{order := <<"cut", _/binary>> = Order}} <- Found],
    Told = [case binary:match(Id, <<"twin">>) of nomatch -> Charge; _ -> Charge#{id := <<Id/binary, "b">>} end
            || #{id := Id} = Charge <- Found],
    case Unread of
        _ when Cut =/= [] -> cut(S);
        %% Each time it says something else that nobody declared.
        [Order] ->
            N = integer_to_binary(count(<<"looked ", Order/binary>>)),
            json(S, encode(#{object => list, note => <<Order/binary, "/lookup-", N/binary>>}));
        [] -> json(S, encode(#{object => list, data => Told, has_more => false}))
    end;
%% A lookup that does not find a charge says nothing about the charge.
provide([<<"/v1/charges/hidden">> | _], _, _, _, S, _) ->
    count(<<"lookups">>),
    problem(S, "404 Not Found", <<"invalid_request_error">>, <<"resource_missing">>);
%% A list in pages of two titles. The source names how it behaves: long-3 has
%% three pages, endless always has another one, and lost-3 loses the first
%% reply for its second page. The titles of wide-3 have 8 KB each and those of
%% huge-3 30 KB. A page of dense-3 has 2500 short ones. The first page of
%% gated-9 waits until the test opens the gate.
provide([<<"/v1/entries">>, Query], Key, Headers, Body, S, Secret) ->
    case maps:from_list(uri_string:dissect_query(Query)) of
        #{<<"source">> := <<"echo-", Form/binary>>} ->
            echo(Form, maps:get(<<"authorization">>, Headers), S, Secret);
        Asked -> entries(Asked, Key, Headers, Body, S)
    end;
%% A parts catalogue. The keys of parts are data, -1 stands for a part that
%% does not exist, and the type of a datum says what lies beside it.
provide([<<"/v1/parts">>, <<"ids=leak">>], _, _, _, S, Secret) ->
    json(S, iolist_to_binary(["{\"batch\":\"b-1\",\"parts\":{\"", Secret, "\":", part("Leak", []), "}}"]));
provide([<<"/v1/parts">>, <<"ids=", Ids/binary>>], _, _, _, S, _) ->
    json(S, iolist_to_binary(["{\"batch\":\"b-1\",\"parts\":", parts(Ids), "}"]));
provide([Path], _, _, _, S, Secret) ->
    reply(lists:last(binary:split(Path, <<"/">>, [global])), S, Secret).

entries(#{<<"source">> := Source, <<"cursor">> := Cursor}, _, _, _, S) ->
    N = case Cursor of <<"first">> -> 1; _ -> binary_to_integer(Cursor) end,
    [Case | Pages] = binary:split(Source, <<"-">>),
    count(<<"pages ", Source/binary>>),
    Asked = count(<<"page ", Source/binary, " ", (integer_to_binary(N))/binary>>),
    Case =:= <<"gated">> andalso N =:= 1 andalso opened(1500),
    More = Case =:= <<"endless">> orelse N < binary_to_integer(hd(Pages)),
    {Count, Fill} = case Case of
        <<"wide">> -> {2, 8000};
        <<"huge">> -> {2, 30000};
        <<"dense">> -> {2500, 0};
        _ -> {2, 0}
    end,
    Title = fun(I) -> iolist_to_binary([Source, "/", integer_to_list(Count * (N - 1) + I), binary:copy(<<"w">>, Fill)]) end,
    Page = #{entries => [Title(I) || I <- lists:seq(1, Count)]},
    case Case =:= <<"lost">> andalso N =:= 2 andalso Asked =:= 1 of
        true -> ok;
        false when More -> json(S, encode(Page#{next => integer_to_binary(N + 1)}));
        false -> json(S, encode(Page))
    end.

opened(0) -> ok;
opened(Tries) -> ets:member(charges, gate) orelse begin timer:sleep(10), opened(Tries - 1) end.

%% Some services repeat the request headers in their reply, as an echo service
%% does. The form says where the credential is and what was done to it.
echo(Form, Header, S, Secret) ->
    Half = byte_size(Secret) div 2,
    Entries = case Form of
        <<"apart">> -> [<<"fine">>];
        <<"whole">> -> [Header];
        <<"base64">> -> [base64:encode(Header)];
        <<"upper">> -> [string:uppercase(Header)];
        <<"masked">> -> [binary:part(Header, 0, byte_size(Header) - 1)];
        <<"split">> -> [binary:part(Secret, 0, Half), binary:part(Secret, Half, byte_size(Secret) - Half)]
    end,
    Body = encode(#{entries => Entries, headers => #{'Authorization' => Header}}),
    head(S, "200 OK", ["X-Echo: ", Header, "\r\nContent-Length: ", integer_to_list(byte_size(Body)), "\r\n"]),
    ssl:send(S, Body).

encode(Term) -> iolist_to_binary(json:encode(Term)).

problem(S, Status, Type, Code) ->
    Body = encode(#{error => #{type => Type, code => Code, message => <<"Synthetic refusal.">>}}),
    head(S, Status, ["Content-Type: application/json\r\nContent-Length: ",
                     integer_to_list(byte_size(Body)), "\r\n"]),
    ssl:send(S, Body).

verb(Method) when is_atom(Method) -> atom_to_binary(Method);
verb(Method) -> Method.

headers(S, Seen) ->
    case ssl:recv(S, 0, 10000) of
        {ok, http_eoh} -> Seen;
        {ok, {http_header, _, _, Name, Value}} -> headers(S, Seen#{string:lowercase(Name) => Value})
    end.

-define(GOOD, <<"{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"lines\":[]},\"internal\":\"dropped\"}">>).

reply(<<"ok">>, S, _) -> json(S, ?GOOD);
reply(<<"write_ok">>, S, _) -> json(S, ?GOOD);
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
reply(<<"declined">>, S, _) -> problem(S, "402 Payment Required", <<"card_error">>, <<"card_declined">>);
%% A declared status with another body is not the provider's answer.
reply(<<"declined_page">>, S, _) -> head(S, "402 Payment Required", "Content-Length: 0\r\n");
reply(<<"created">>, S, _) ->
    head(S, "201 Created", ["Content-Length: ", integer_to_list(byte_size(?GOOD)), "\r\n"]),
    ssl:send(S, ?GOOD);
reply(<<"other_status">>, S, _) ->
    json(S, <<"{\"id\":\"ch_1\",\"status\":\"mystery\",\"amount\":1200}">>);
reply(<<"nested">>, S, _) ->
    json(S, <<"{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"note\":\"n\",\"lines\":[{\"n\":1},{\"n\":2}]}}">>);
reply(<<"null_note">>, S, _) ->
    json(S, <<"{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"note\":null,\"lines\":[]}}">>);
reply(<<"wrong_note">>, S, _) ->
    json(S, <<"{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"note\":5,\"lines\":[]}}">>);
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
%% A credential of digits alone fits in a number.
reply(<<"reflect_number">>, S, Secret) ->
    json(S, iolist_to_binary(["{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":", Secret, ",\"extra\":{\"lines\":[]}}"]));
reply(<<"reflect_undeclared">>, S, Secret) ->
    Body = iolist_to_binary(["{\"id\":\"ch_1\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"lines\":[]},\"debug\":\"", Secret, "\"}"]),
    head(S, "200 OK", ["X-Echo: ", Secret, "\r\nContent-Length: ", integer_to_list(byte_size(Body)), "\r\n"]),
    ssl:send(S, Body);
reply(_, S, _) -> head(S, "404 Not Found", "Content-Length: 0\r\n").

reflected(Text) ->
    iolist_to_binary(["{\"id\":\"token ", Text, "\",\"status\":\"paid\",\"amount\":1200,\"extra\":{\"lines\":[]}}"]).

drip(_, 0) -> ok;
drip(S, N) ->
    timer:sleep(100),
    case ssl:send(S, " ") of ok -> drip(S, N - 1); _ -> ok end.

chunk(Bytes) -> [integer_to_list(byte_size(Bytes), 16), "\r\n", Bytes, "\r\n"].

cut(S) ->
    head(S, "200 OK", "Content-Type: application/json\r\nContent-Length: 500\r\n"),
    ssl:send(S, <<"{\"id\":\"ch_">>).

json(S, Body) ->
    head(S, "200 OK", ["Content-Type: application/json\r\nContent-Length: ",
                       integer_to_list(byte_size(Body)), "\r\n"]),
    ssl:send(S, Body).

head(S, Status, Lines) ->
    ssl:send(S, ["HTTP/1.1 ", Status, "\r\nRequest-Id: req_1\r\n", Lines, "\r\n"]).

%% Only these orders say what they were paid with, and each in its own form.
source(<<"card">>) -> #{source => #{type => card, last4 => <<"4242">>}};
source(<<"bank">>) -> #{source => #{type => bank, bank => #{name => <<"north">>}}};
source(_) -> #{}.

parts(<<"none">>) -> "[]";
parts(<<"7">>) -> ["{\"7\":", part("Dye", [fact("shade", "colour", "\"red\"")]), "}"];
parts(<<"odd">>) -> ["{\"5\":\"gone\",\"8\":", part("Oil", [fact("shade", "string", "5"), fact("use", "string", "\"oil\"")]), "}"];
parts(<<"absent">>) -> "{\"-1\":{\"missing\":true}}";
parts(_) ->
    ["{\"-1\":{\"missing\":true},\"44469\":",
     part("Bolt", [fact("mass", "quantity", "{\"amount\":12,\"unit\":\"g\"}"), fact("note", "string", "\"zinc\""),
                   "{\"name\":\"origin\",\"datum\":{\"type\":\"unknown\"}}"]), "}"].

part(Label, Facts) -> ["{\"label\":\"", Label, "\",\"facts\":[", lists:join(",", Facts), "]}"].

fact(Name, Type, Value) ->
    ["{\"name\":\"", Name, "\",\"datum\":{\"type\":\"", Type, "\",\"value\":", Value, "}}"].
