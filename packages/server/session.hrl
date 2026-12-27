%% A browser that has signed in, as a row. The cookie holds a random secret. The row has its
%% SHA-256 and, sealed with the key of the service, the digest of the token that opened it. So
%% a copy of the table opens no session, and a row without the key belongs to nobody. Each
%% request resolves the token again, and one that somebody took away ends its sessions. The end
%% is in the seal too, so nobody prolongs a session in the table.
%% A person signs in again after this time, however often they come.
-define(SESSION_TIME, "12 hours").
-define(SESSION_SECONDS, "43200").
%% How many ended rows one sign-in deletes at most. Nothing else deletes them.
-define(SESSIONS_ENDED, "100").

session_store({guarded, _, _, {postgres, Pool, Storage}}) -> {Pool, Storage};
session_store({people, _, {postgres, Pool, Storage}}) -> {Pool, Storage}.

session_open(Digest, Owner) ->
    {Pool, {Schema, Seal}} = session_store(Owner),
    Secret = crypto:strong_rand_bytes(32),
    Id = crypto:hash(sha256, Secret),
    Ends = erlang:system_time(second) + list_to_integer(?SESSION_SECONDS),
    Sealed = seal_original(Seal, session_aad(Seal, Id), <<Ends:64, Digest/binary>>),
    _ = pg_cached(Pool, <<"aiv_session_open">>, <<
        "INSERT INTO ", Schema/binary, ".sessions (id, ends, sealed) "
        "VALUES ($1, pg_catalog.now() + interval '" ?SESSION_TIME "', $2)"
    >>, [Id, Sealed]),
    %% Two of these at once can meet at the same rows. The next sign-in deletes what is left.
    try pg_cached(Pool, <<"aiv_sessions_ended">>, <<
        "DELETE FROM ", Schema/binary, ".sessions WHERE id = ANY (ARRAY(SELECT id FROM ",
        Schema/binary, ".sessions WHERE ends <= pg_catalog.now() ORDER BY ends LIMIT " ?SESSIONS_ENDED "))"
    >>, []) catch _:_ -> ok end,
    binary:encode_hex(Secret, lowercase).

%% The digest of the token behind a cookie, or nobody.
session_person(Text, Owner) ->
    {Pool, {Schema, Seal}} = session_store(Owner),
    Id = session_id(Text),
    case Id =/= none andalso pg_cached(Pool, <<"aiv_session">>, <<
        "SELECT sealed FROM ", Schema/binary, ".sessions WHERE id = $1 AND ends > pg_catalog.now()"
    >>, [Id]) of
        #{rows := [[Sealed]]} -> session_unseal(Seal, Id, Sealed);
        _ -> nobody
    end.

session_end(Text, Owner) ->
    {Pool, {Schema, _}} = session_store(Owner),
    case session_id(Text) of
        none -> ok;
        Id ->
            _ = pg_cached(Pool, <<"aiv_session_end">>, <<
                "DELETE FROM ", Schema/binary, ".sessions WHERE id = $1"
            >>, [Id]),
            ok
    end.

session_id(Text) ->
    try match = hex(Text), crypto:hash(sha256, binary:decode_hex(Text)) catch error:_ -> none end.

session_aad(#{context := Context}, Id) -> <<"aiv/session/1", 0, Context/binary, 0, Id/binary>>.

%% A row under an earlier key belongs to nobody, so a change of the key ends every session.
session_unseal(#{algorithm := Cipher, data := Key} = Seal, Id, <<Nonce:12/binary, Tag:16/binary, Body/binary>>) ->
    case crypto:crypto_one_time_aead(Cipher, Key, Nonce, Body, session_aad(Seal, Id), Tag, false) of
        error -> nobody;
        <<Ends:64, Digest/binary>> ->
            case Ends > erlang:system_time(second) of true -> Digest; false -> nobody end
    end.
