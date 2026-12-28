%% Aiv PostgreSQL v3.0 transport and startup. Only this process owns the
%% socket. A connection carries its deadline, never credentials or a proof.
%% Protocol references: PostgreSQL 19 §§54.2, 54.3, 54.7 and RFCs 5802/7677.
aiv_pg_open(Options, Deadline) ->
    process_flag(sensitive, true),
    Password = proplists:get_value(password, Options),
    %% Restrict this profile to printable ASCII. It is already SASLprep
    %% normalized. Never guess whether to normalize other password bytes.
    case is_binary(Password) andalso byte_size(Password) =< 1024 andalso
         re:run(Password, <<"\\A[ -~]+\\z">>, [{capture,none}]) =:= match of
        true -> ok;
        false -> error(aiv_pg_password_encoding)
    end,
    try
        Startup = aiv_pg_startup(Options),
        Limit = min(Deadline, erlang:monotonic_time(millisecond) +
                    proplists:get_value(connect_timeout, Options, 3000)),
        Conn = aiv_pg_connect(Options, Limit),
        try
            ok = aiv_pg_send(Conn, Startup),
            ok = aiv_pg_scram(Conn, Password),
            ok = aiv_pg_ready(Conn, 128, #{}),
            _ = aiv_pg_timeout(Limit),
            setelement(3, Conn, Deadline)
        catch _:_ ->
            aiv_pg_close(Conn),
            error(aiv_pg_unavailable)
        end
    catch _:_ -> error(aiv_pg_unavailable) end.

aiv_pg_timeout(infinity) -> 5000;
aiv_pg_timeout(Deadline) ->
    Remaining = Deadline - erlang:monotonic_time(millisecond),
    true = Remaining > 0,
    min(Remaining, 5000).

aiv_pg_connect(Options, Limit) ->
    Host = proplists:get_value(hostname, Options),
    Port = proplists:get_value(port, Options),
    TLS = proplists:get_value(ssl, Options),
    Address = case {Host,TLS} of
        {<<"127.0.0.1">>,_} -> {127,0,0,1};
        {_,[_|_]} -> binary_to_list(Host)
    end,
    Timeout = aiv_pg_timeout(Limit),
    {ok, Socket} = gen_tcp:connect(Address, Port, [
        binary, {active,false}, {packet,raw}, {nodelay,true},
        {send_timeout,Timeout}, {send_timeout_close,true}
    ], Timeout),
    try
        case TLS of
            undefined -> {gen_tcp, Socket, Limit};
            [_|_] ->
                %% pg_transport/2 supplies a verified DNS name and pinned roots.
                verify_peer = proplists:get_value(verify, TLS),
                [_|_] = proplists:get_value(server_name_indication, TLS),
                [_|_] = proplists:get_value(cacerts, TLS),
                ok = gen_tcp:send(Socket, <<8:32, 80877103:32>>),
                {ok, <<"S">>} = gen_tcp:recv(Socket, 0, aiv_pg_timeout(Limit)),
                Server = {aiv_pg_agreed, Address, Port},
                case ssl:connect(Socket, TLS, aiv_pg_timeout(Limit)) of
                    {ok, Secure} ->
                        persistent_term:put(Server, true),
                        {ssl, Secure, Limit};
                    {error, {tls_alert, {Alert, _}}} when Alert =:= handshake_failure; Alert =:= protocol_version ->
                        aiv_pg_disagreed(Options, Server)
                end
        end
    catch _:_ ->
        gen_tcp:close(Socket),
        error(aiv_pg_unavailable)
    end.

%% Whoever records a connection today should not read it with a quantum computer later. OTP
%% offers the hybrid key exchange first and the classical ones after it. The end of the handshake
%% covers that list, so nobody on the way can shorten it. The variable accepts nothing else.
aiv_pg_key_exchange(false) -> [{versions, ['tlsv1.3', 'tlsv1.2']}];
aiv_pg_key_exchange("hybrid") -> [{versions, ['tlsv1.3']}, {supported_groups, [x25519mlkem768]}];
aiv_pg_key_exchange(_) -> aiv_pg_stop("AIV_PG_KEY_EXCHANGE can only be hybrid. Correct the value or remove the variable.").

%% Before the first connection to a server nothing runs, so the program ends and says why. A
%% service that runs already goes on, and no answer of it says anything about its database.
aiv_pg_disagreed(Options, Server) ->
    true = proplists:is_defined(supported_groups, proplists:get_value(ssl, Options))
           andalso not persistent_term:get(Server, false),
    aiv_pg_stop(proplists:get_value(variable, Options) ++ ": PostgreSQL did not agree to the key exchange X25519MLKEM768 over TLS 1.3, and AIV_PG_KEY_EXCHANGE=hybrid accepts no other. In postgresql.conf set ssl_groups = 'X25519MLKEM768:X25519:prime256v1' and reload PostgreSQL. That needs PostgreSQL 18 and OpenSSL 3.5 or later. Or remove the variable. Then somebody who records this connection today can read it once a quantum computer exists.").

%% The Kit knows this status, and says the same for a worker of its own.
aiv_pg_stop(Why) ->
    io:put_chars(standard_error, [Why, $\n]),
    halt(78).

aiv_pg_close({gen_tcp, Socket, _}) ->
    try gen_tcp:close(Socket) catch _:_ -> ok end, ok;
aiv_pg_close({ssl, Socket, _}) ->
    try ssl:close(Socket, 500) catch _:_ -> ok end, ok.

aiv_pg_send({Transport, Socket, Deadline}, Data) ->
    Timeout = [{send_timeout,aiv_pg_timeout(Deadline)}],
    ok = case Transport of
        gen_tcp -> inet:setopts(Socket, Timeout);
        ssl -> ssl:setopts(Socket, Timeout)
    end,
    ok = Transport:send(Socket, Data).

aiv_pg_recv(Conn) -> aiv_pg_recv(Conn, 16 * 1024 * 1024).

aiv_pg_recv({Transport, Socket, Deadline}, Max) ->
    {ok, <<Tag, Length:32>>} = Transport:recv(Socket, 5, aiv_pg_timeout(Deadline)),
    true = Length >= 4 andalso Length =< Max + 4,
    case Length of
        4 -> {Tag, <<>>};
        _ ->
            {ok, Data} = Transport:recv(Socket, Length - 4, aiv_pg_timeout(Deadline)),
            {Tag, Data}
    end.

aiv_pg_name(Name) when is_binary(Name), byte_size(Name) > 0, byte_size(Name) =< 63 ->
    Name = unicode:characters_to_binary(Name, utf8, utf8),
    nomatch = re:run(Name, <<"[\\x00-\\x1f\\x7f]">>, [{capture,none}]),
    Name.

aiv_pg_startup(Options) ->
    User = aiv_pg_name(proplists:get_value(username, Options)),
    Database = aiv_pg_name(proplists:get_value(database, Options)),
    %% Keep all settings fixed. No supplied name or value may insert another
    %% startup parameter, including through a percent-encoded zero byte.
    [{search_path, <<"pg_catalog,pg_temp">>},
     {default_transaction_isolation, <<"read committed">>},
     {synchronous_commit, <<"on">>}] = proplists:get_value(parameters, Options),
    %% With a limit PostgreSQL ends every statement of this connection itself. These are the
    %% connections of the requests, which send a few statements again and again. A list of names
    %% among the parameters makes PostgreSQL plan such a statement each time, which costs more
    %% than running it. Every step goes along an index, so one plan is right for all of them. It
    %% can come from the first minute of a service, so it reads no table as a whole, however small.
    Timeout = case proplists:get_value(statement_limit, Options) of
        undefined -> <<>>;
        Limit when is_integer(Limit), Limit > 0 ->
            <<"statement_timeout",0,(integer_to_binary(Limit))/binary,0, "plan_cache_mode",0,"force_generic_plan",0,
              "enable_seqscan",0,"off",0>>
    end,
    Body = <<3:16,0:16, "user",0,User/binary,0, "database",0,Database/binary,0,
             "client_encoding",0,"UTF8",0, "search_path",0,"pg_catalog,pg_temp",0,
             "default_transaction_isolation",0,"read committed",0,
             "synchronous_commit",0,"on",0,Timeout/binary,0>>,
    <<(byte_size(Body) + 4):32, Body/binary>>.

aiv_pg_scram(Conn, Password) ->
    {$R, <<10:32, Mechanisms/binary>>} = aiv_pg_recv(Conn, 4096),
    [<<>>, <<>> | Offered] = lists:reverse(binary:split(Mechanisms, <<0>>, [global])),
    false = lists:member(<<>>, Offered),
    true = lists:member(<<"SCRAM-SHA-256">>, Offered),
    Nonce = base64:encode(crypto:strong_rand_bytes(24)),
    %% PostgreSQL authenticates the startup user. The SASL name is empty.
    Bare = <<"n=,r=", Nonce/binary>>,
    First = <<"n,,", Bare/binary>>,
    ok = aiv_pg_sasl_send(Conn, <<"SCRAM-SHA-256",0,(byte_size(First)):32,First/binary>>),
    {$R, <<11:32, Challenge/binary>>} = aiv_pg_recv(Conn, 4096),
    [<<"r=",Combined/binary>>, <<"s=",Encoded/binary>>, <<"i=",Count/binary>>] =
        binary:split(Challenge, <<",">>, [global]),
    <<Nonce:32/binary, Extra/binary>> = Combined,
    true = byte_size(Extra) > 0 andalso byte_size(Extra) =< 256,
    match = re:run(Extra, <<"\\A[!-~]+\\z">>, [{capture,none}]),
    Salt = base64:decode(Encoded),
    true = byte_size(Salt) >= 16 andalso byte_size(Salt) =< 128,
    Encoded = base64:encode(Salt),
    true = byte_size(Count) =< 7,
    Iterations = binary_to_integer(Count),
    Count = integer_to_binary(Iterations),
    true = Iterations >= 4096 andalso Iterations =< 1000000,
    Final = <<"c=biws,r=", Combined/binary>>,
    Auth = [Bare, $,, Challenge, $,, Final],
    Salted = crypto:pbkdf2_hmac(sha256, Password, Salt, Iterations, 32),
    ClientKey = crypto:mac(hmac, sha256, Salted, <<"Client Key">>),
    ClientSignature = crypto:mac(hmac, sha256, crypto:hash(sha256, ClientKey), Auth),
    Proof = base64:encode(crypto:exor(ClientKey, ClientSignature)),
    ServerKey = crypto:mac(hmac, sha256, Salted, <<"Server Key">>),
    Signature = base64:encode(crypto:mac(hmac, sha256, ServerKey, Auth)),
    ok = aiv_pg_sasl_send(Conn, <<Final/binary,",p=",Proof/binary>>),
    {$R, <<12:32, "v=", Verification:44/binary>>} = aiv_pg_recv(Conn, 4096),
    true = crypto:hash_equals(Signature, Verification),
    {$R, <<0:32>>} = aiv_pg_recv(Conn, 4096),
    ok.

aiv_pg_sasl_send(Conn, Bytes) ->
    aiv_pg_send(Conn, <<$p, (byte_size(Bytes)+4):32, Bytes/binary>>).

aiv_pg_ready(Conn, N, Seen) when N > 0 ->
    case aiv_pg_recv(Conn, 8192) of
        {$S, Bytes} ->
            [Name,Value,<<>>] = binary:split(Bytes, <<0>>, [global]),
            false = maps:is_key(Name, Seen),
            aiv_pg_ready(Conn, N-1, Seen#{Name => Value});
        {$K, <<_:64>>} -> aiv_pg_ready(Conn, N-1, Seen);
        {$N, _} -> aiv_pg_ready(Conn, N-1, Seen);
        {$Z, <<"I">>} ->
            #{<<"client_encoding">> := <<"UTF8">>, <<"server_encoding">> := <<"UTF8">>} = Seen,
            ok
    end.
