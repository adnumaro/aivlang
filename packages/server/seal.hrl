%% Only the trusted host sees key material. The approved storage policy names
%% the environment variable, never the secret. No default, password or fallback.
seal_keys(Scope, Policy) -> seal_keys(Scope, Policy, aiv_shape()).

seal_keys(Scope, {Cipher, KeyId, Env, _Role}, Shape) ->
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
    Context = <<"AIV2", (byte_size(Scope)):16, Scope/binary, Shape/binary,
                0, Cipher/binary, 0, KeyId/binary>>,
    %% RFC 5869 §2.3, §3.3. The root must be 32 random bytes. Each purpose
    %% needs one SHA-256 block of HKDF-Expand. Only the proof is published.
    Expand = fun(Label) -> crypto:mac(hmac, sha256, Root, [Label, 0, Context, 1]) end,
    Keys = seal_profile(Expand),
    Keys#{algorithm => Algorithm, cipher => Cipher, key_id => KeyId, context => Context,
      data => Expand(<<"frame">>), index => Expand(<<"lookup">>),
      proof => binary:encode_hex(Expand(<<"proof">>), lowercase)}.

seal_index(#{index := Index}, Kind, Value) ->
    crypto:mac(hmac, sha256, Index, [Kind, 0, Value]).

seal_metadata(Seal, #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command) ->
    %% In a service with kinds of record two kinds can have the same key.
    Name = case Command of #{<<"kind">> := Tag} -> <<Tag/binary, 0, Key/binary>>; _ -> Key end,
    [seal_index(Seal, <<"request">>, Id), seal_index(Seal, <<"entity">>, Name), V + 1].

seal_aad(#{context := Context}, Position, Request, Entity, Revision)
        when byte_size(Request) =:= 32, byte_size(Entity) =:= 32,
             Revision > 0, Revision =< 9223372036854775807 ->
    <<Context/binary, 0, Position:64, Request/binary, Entity/binary, Revision:64>>.

seal_frame(Seal, Position, Command, Bytes) ->
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    AAD = seal_aad(Seal, Position, Request, Entity, Revision),
    [Request, Entity, Revision, seal_pack(Seal, AAD, Bytes)].

%% Keep the 12-byte nonce and complete 16-byte tag separate from the
%% ciphertext until the final encoding, so both formats copy the body once.
seal_encrypt(#{algorithm := Cipher, data := Key}, AAD, Bytes) ->
    Nonce = crypto:strong_rand_bytes(12),
    {Body, Tag} = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Bytes, AAD, 16, true),
    {<<Nonce/binary, Tag/binary>>, Body}.

seal_original(Seal, AAD, Bytes) ->
    {NonceTag, Body} = seal_encrypt(Seal, AAD, Bytes),
    <<NonceTag/binary, Body/binary>>.

-ifdef(AIV_DOCUMENTS).
%% The page proof authenticates the existing keyed indexes and revision
%% independently of the payload. Bind the format to the AEAD too, so that
%% stripping the proof cannot turn a new frame into a valid legacy one.
seal_profile(Expand) -> #{revision => Expand(<<"document-revision-v1">>)}.

seal_revision_mac(#{revision := Key}, AAD, Size, NonceTag)
        when Size > 68, Size =< ?MAX_FRAME + 28, byte_size(NonceTag) =:= 28 ->
    crypto:mac(hmac, sha256, Key, [AAD, <<Size:32>>, NonceTag]).

%% Keep the entire 1 MiB command budget and the existing SQL constraints.
%% Only the last 40 bytes of that budget require the original encoding.
seal_pack(Seal, AAD, Bytes) when byte_size(Bytes) =< ?MAX_FRAME - 40 ->
    Bound = <<AAD/binary, "AIVDOC01">>,
    {NonceTag, Body} = seal_encrypt(Seal, Bound, Bytes),
    Proof = seal_revision_mac(Seal, Bound, byte_size(Body) + 68, NonceTag),
    <<"AIVDOC01", Proof/binary, NonceTag/binary, Body/binary>>;
seal_pack(Seal, AAD, Bytes) -> seal_original(Seal, AAD, Bytes).

%% A legacy random nonce can also begin with the marker. In that case
%% only a full legacy AEAD check can establish a valid revision.
seal_header(Seal, AAD, Size, <<"AIVDOC01", Proof:32/binary, NonceTag:28/binary, _/binary>>) ->
    Bound = <<AAD/binary, "AIVDOC01">>,
    case crypto:hash_equals(Proof, seal_revision_mac(Seal, Bound, Size, NonceTag)) of
        true -> {indexed, Bound};
        false -> unverified
    end.

seal_unpack(Seal, AAD, <<"AIVDOC01", _:32/binary, Encrypted/binary>> = Frame) ->
    case seal_header(Seal, AAD, byte_size(Frame), Frame) of
        {indexed, Bound} -> {Bound, Encrypted};
        unverified -> {AAD, Frame}
    end;
seal_unpack(_, AAD, Frame) -> {AAD, Frame}.
-else.
seal_profile(_) -> #{}.
seal_pack(Seal, AAD, Bytes) -> seal_original(Seal, AAD, Bytes).
seal_unpack(_, AAD, Frame) -> {AAD, Frame}.
-endif.

-ifdef(AIV_GATED).
-define(PARSE_STORED(Bytes), gate_stored(Bytes)).
-else.
-define(PARSE_STORED(Bytes), parse(Bytes)).
-endif.

open_frame(#{algorithm := Cipher, data := Key} = Seal, Position, [Request, Entity, Revision, Frame])
        when byte_size(Frame) > 28, byte_size(Frame) =< ?MAX_FRAME + 28 ->
    Base = seal_aad(Seal, Position, Request, Entity, Revision),
    {AAD, <<Nonce:12/binary, Tag:16/binary, Body/binary>>} = seal_unpack(Seal, Base, Frame),
    Bytes = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Body, AAD, Tag, false),
    true = is_binary(Bytes),
    {write, Command} = ?PARSE_STORED(Bytes),
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    {Command, Bytes}.
