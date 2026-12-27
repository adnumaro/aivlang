%% The host of a web service or of pages links this listener. Read private deployment
%% inputs once, after everything else has opened.
-include_lib("public_key/include/public_key.hrl").

https_listener(File) ->
    fun(Port, Options, State) ->
        process_flag(sensitive, true),
        try
            %% With a directory the host has asked for its user before.
            Uid = case State of {guarded, {_, Own}, _, _} -> Own; _ -> effective_uid() end,
            {ok, _} = application:ensure_all_started(ssl),
            case https_config(File, Uid) of
                %% A proxy on this machine has the certificate, and passes the name on that
                %% people use. Nobody else can reach a listener without one.
                {proxy, Host} ->
                    true = Port > 0,
                    {ok, L} = gen_tcp:listen(Port, [{ip, {127,0,0,1}} | Options]),
                    {{gen_tcp, L}, <<"https://">>, Host};
                {Bind, Host, Credentials} ->
                    {ok, L} = ssl:listen(Port, [
                        {ip, Bind}, {versions, ['tlsv1.3']}, {certs_keys, [Credentials]},
                        {log_level, none} | Options
                    ]),
                    {ok, {Bind, Actual}} = ssl:sockname(L),
                    Authority = case Actual of
                        443 -> Host;
                        _ -> <<Host/binary, ":", (integer_to_binary(Actual))/binary>>
                    end,
                    {{ssl, L}, <<"https://">>, Authority}
            end
        catch _:_ ->
            %% OTP errors can contain private paths, options or decoded keys.
            io:format(standard_error, "Aiv HTTPS unavailable. Check the private deployment file, certificate, key and binding.~n", []),
            halt(74)
        end
    end.

https_config(File, Uid) ->
    absolute = filename:pathtype(File),
    case decode(snapshot({File, Uid})) of
        #{<<"host">> := Host} = Only when map_size(Only) =:= 1 -> _ = https_host(Host), {proxy, Host};
        Config -> https_config(Config, Uid, certificate)
    end.

https_config(Config, Uid, certificate) ->
    #{<<"host">> := Host, <<"cert_file">> := CertFile, <<"key_file">> := KeyFile} =
        Required = maps:remove(<<"bind">>, Config),
    3 = map_size(Required),
    {ok, Bind} = https_ipv4(maps:get(<<"bind">>, Config, <<"127.0.0.1">>)),
    Reference = https_host(Host),
    [Leaf | _] = Chain = lists:map(fun({'Certificate', Der, not_encrypted}) ->
        _ = public_key:pkix_decode_cert(Der, otp),
        Der
    end, https_pem(CertFile, Uid)),
    true = public_key:pkix_verify_hostname(Leaf, [Reference],
        [{match_fun, public_key:pkix_verify_hostname_match_fun(https)}]),
    [{Type, Key, not_encrypted} = Entry] = https_pem(KeyFile, Uid),
    %% Compare only the public fields supplied by OTP. TLS authenticates
    %% possession of the private key during the handshake.
    #'OTPCertificate'{tbsCertificate = Tbs} = public_key:pkix_decode_cert(Leaf, otp),
    Info = Tbs#'OTPTBSCertificate'.subjectPublicKeyInfo,
    ok = https_pair(Info#'OTPSubjectPublicKeyInfo'.subjectPublicKey,
                    public_key:pem_entry_decode(Entry)),
    {Bind, Host, #{cert => Chain, key => {Type, Key}}}.

https_pair(#'RSAPublicKey'{modulus = N, publicExponent = E},
           #'RSAPrivateKey'{modulus = N, publicExponent = E}) -> ok;
https_pair(#'ECPoint'{point = Point}, #'ECPrivateKey'{publicKey = Point}) -> ok.

https_pem(Name, Uid) when is_binary(Name) ->
    Path = unicode:characters_to_list(Name),
    absolute = filename:pathtype(Path),
    public_key:pem_decode(snapshot({Path, Uid})).

https_ipv4(Text) when is_binary(Text) ->
    inet:parse_ipv4strict_address(binary_to_list(Text)).

%% A single canonical DNS name or IPv4 address. The listener supplies the
%% port, including when the OS allocates it. No URL, wildcard or second port.
https_host(Host) when is_binary(Host), byte_size(Host) =< 253 ->
    case https_ipv4(Host) of
        {ok, IP} when IP =/= {0,0,0,0} -> {ip, IP};
        {error, einval} ->
            Labels = binary:split(Host, <<".">>, [global]),
            lists:foreach(fun(Label) ->
                match = re:run(Label, <<"\\A[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\\z">>,
                               [{capture, none}])
            end, Labels),
            <<First, _/binary>> = lists:last(Labels),
            true = First >= $a andalso First =< $z,
            {dns_id, binary_to_list(Host)}
    end.
