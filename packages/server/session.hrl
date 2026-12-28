%% A browser that has signed in, as a row. The cookie holds a random secret. The row has its
%% SHA-256 and, sealed with the key of the service, the digest of the token that opened it and when
%% that was. So a copy of the table opens no session, and a row without the key belongs to nobody.
%% Each request resolves the token again, and one that somebody took away ends its sessions.
%% How long a session lasts stands in the form of the pages (own_session_minutes). The program that
%% answers compares that with the beginning, so a shorter time ends older sessions too, and nobody
%% who writes the table prolongs one. `ends` says which rows are over and can go.

%% How many ended rows one sign-in deletes at most. Nothing else deletes them.
-define(SESSIONS_ENDED, "100").

session_store({guarded, _, _, {postgres, Pool, Storage}}) -> {Pool, Storage};
session_store({people, _, {postgres, Pool, Storage}}) -> {Pool, Storage}.

session_open(Digest, Owner) ->
    {Pool, {Schema, Seal}} = session_store(Owner),
    Secret = crypto:strong_rand_bytes(32),
    Id = crypto:hash(sha256, Secret),
    Sealed = seal_row(Seal, <<"session">>, [Id], <<(erlang:system_time(second)):64, Digest/binary>>),
    _ = pg_cached(Pool, <<"aiv_session_open">>, <<
        "INSERT INTO ", Schema/binary, ".sessions (id, ends, sealed) "
        "VALUES ($1, pg_catalog.now() + interval '", (integer_to_binary(own_session_minutes()))/binary, " minutes', $2)"
    >>, [Id, Sealed]),
    %% Two of these at once can meet at the same rows. The next sign-in deletes what is left.
    try pg_cached(Pool, <<"aiv_sessions_ended">>, <<
        "DELETE FROM ", Schema/binary, ".sessions WHERE id = ANY (ARRAY(SELECT id FROM ",
        Schema/binary, ".sessions WHERE ends <= pg_catalog.now() ORDER BY ends LIMIT " ?SESSIONS_ENDED "))"
    >>, []) catch _:_ -> ok end,
    binary:encode_hex(Secret, lowercase).

%% The digest of the token behind a cookie, or nobody. A session that is over for this program is
%% over for good, also if the form gets a longer time later.
session_person(Text, Owner) ->
    {Pool, {Schema, Seal}} = session_store(Owner),
    Id = session_id(Text),
    case Id =/= none andalso pg_cached(Pool, <<"aiv_session">>, <<
        "SELECT sealed FROM ", Schema/binary, ".sessions WHERE id = $1 AND ends > pg_catalog.now()"
    >>, [Id]) of
        #{rows := [[Sealed]]} ->
            case session_unseal(Seal, Id, Sealed) of
                over -> ok = session_end(Text, Owner), nobody;
                Person -> Person
            end;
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

%% A row under an earlier key belongs to nobody, so a change of the key ends every session.
session_unseal(Seal, Id, Sealed) ->
    case seal_row_open(Seal, <<"session">>, [Id], Sealed) of
        error -> nobody;
        <<Began:64, Digest/binary>> ->
            case Began + 60 * own_session_minutes() > erlang:system_time(second) of true -> Digest; false -> over end
    end.
