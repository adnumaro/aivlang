%% Only the trusted host sees key material. The approved storage policy names
%% the environment variable, never the secret. No default, password or fallback.
seal_keys(Scope, {Cipher, KeyId, Env, _Role}) ->
    Algorithm = case Cipher of
        <<"aes-256-gcm">> -> aes_256_gcm;
        <<"chacha20-poly1305">> -> chacha20_poly1305
    end,
    true = lists:member(Algorithm, crypto:supports(ciphers)),
    <<Encoded:64/binary>> = list_to_binary(os:getenv(Env)),
    <<Root:32/binary>> = binary:decode_hex(Encoded),
    match = re:run(KeyId, <<"\\A[A-Za-z0-9][A-Za-z0-9._-]{0,62}\\z">>, [{capture, none}]),
    %% Scope is length-prefixed because a file lease contains random bytes.
    %% The remaining fields exclude NUL.
    Context = <<"AIV2", (byte_size(Scope)):16, Scope/binary, (aiv_shape())/binary,
                0, Cipher/binary, 0, KeyId/binary>>,
    %% RFC 5869 §2.3, §3.3. The root must be 32 random bytes. Each purpose
    %% needs one SHA-256 block of HKDF-Expand. Only the proof is published.
    Expand = fun(Label) -> crypto:mac(hmac, sha256, Root, [Label, 0, Context, 1]) end,
    #{algorithm => Algorithm, cipher => Cipher, key_id => KeyId, context => Context,
      data => Expand(<<"frame">>), index => Expand(<<"lookup">>),
      proof => binary:encode_hex(Expand(<<"proof">>), lowercase)}.

seal_index(#{index := Index}, Kind, Value) ->
    crypto:mac(hmac, sha256, Index, [Kind, 0, Value]).

seal_metadata(Seal, #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V}) ->
    [seal_index(Seal, <<"request">>, Id), seal_index(Seal, <<"entity">>, Key), V + 1].

seal_aad(#{context := Context}, Position, Request, Entity, Revision)
        when byte_size(Request) =:= 32, byte_size(Entity) =:= 32,
             Revision > 0, Revision =< 9223372036854775807 ->
    <<Context/binary, 0, Position:64, Request/binary, Entity/binary, Revision:64>>.

%% The database stores exactly a 12-byte nonce, the complete 16-byte tag
%% and the ciphertext. File commits also carry the two indexes and revision.
seal_frame(#{algorithm := Cipher, data := Key} = Seal, Position, Command, Bytes) ->
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    AAD = seal_aad(Seal, Position, Request, Entity, Revision),
    Nonce = crypto:strong_rand_bytes(12),
    {Body, Tag} = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Bytes, AAD, 16, true),
    [Request, Entity, Revision, <<Nonce/binary, Tag/binary, Body/binary>>].

-ifdef(AIV_GATED).
-define(PARSE_STORED(Bytes), gate_stored(Bytes)).
-else.
-define(PARSE_STORED(Bytes), parse(Bytes)).
-endif.

open_frame(#{algorithm := Cipher, data := Key} = Seal, Position,
           [Request, Entity, Revision, <<Nonce:12/binary, Tag:16/binary, Body/binary>>])
        when byte_size(Body) > 0, byte_size(Body) =< ?MAX_FRAME ->
    AAD = seal_aad(Seal, Position, Request, Entity, Revision),
    Bytes = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Body, AAD, Tag, false),
    true = is_binary(Bytes),
    {write, Command} = ?PARSE_STORED(Bytes),
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    {Command, Bytes}.
