%% Administrative entry points never start a listener or call the voter.
seal_check(Name) ->
    seal_admin(fun() ->
        #{proof := Proof} = pg_keys(pg_namespace(Name), aiv_storage()),
        Proof
    end).

seal_verify(Name) ->
    seal_admin(fun() ->
        json:encode(#{rows => pg_verify(pg_namespace(Name))})
    end).

seal_migrate(Name, OldCipher, OldId, OldEnv) ->
    seal_admin(fun() ->
        Old = {list_to_binary(OldCipher), list_to_binary(OldId), OldEnv, undefined},
        json:encode(#{rows => pg_migrate(pg_namespace(Name), {rotate, Old})})
    end).

seal_import(Name) ->
    seal_admin(fun() ->
        json:encode(#{rows => pg_migrate(pg_namespace(Name), import)})
    end).

seal_admin(Fun) ->
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    ok = logger:set_primary_config(level, none),
    try
        Output = Fun(),
        ok = file:write(standard_io, [Output, $\n])
    catch _:_ -> halt(74) end.
