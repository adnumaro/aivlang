%% Administrative entry points never start a listener or call the voter.
seal_check(Name) ->
    seal_admin(fun() ->
        {Told, _} = pg_given(pg_namespace(Name)),
        json:encode(Told)
    end).

%% The Kit has no key, and this program has no way to the database. So the row of `keys` comes in
%% the first line of the input, or an empty line for a namespace that is new. The Kit hears the
%% confirmation that it compares with the contract, and gets the row that it stores for a new one.
pg_given(Ns) ->
    {ok, Line} = file:read_line(standard_io),
    {{Env, _}, Scope} = {aiv_storage(), pg_scope(Ns)},
    case string:lexemes(string:trim(Line), " ") of
        [] ->
            {[Mark, Sealed], #{proof := Proof} = Seal} = pg_fresh(Ns),
            {#{proof => Proof, mark => binary:encode_hex(Mark), sealed => binary:encode_hex(Sealed)}, Seal};
        [_, _] = Row ->
            Root = seal_root(Env),
            case seal_unwrap(Root, Scope, aiv_shape(), [binary:decode_hex(Hex) || Hex <- Row]) of
                [_ | _] = Keys -> #{proof := Proof} = Seal = pg_keys(Root, Scope, Keys), {#{proof => Proof}, Seal};
                Why -> {#{refused => Why}, none}
            end
    end.

seal_verify(Name) ->
    seal_admin(fun() ->
        seal_rows(fun() -> pg_verify(pg_namespace(Name)) end)
    end).

%% Another root. `wrap` leaves everything else as it is, and `renew` gives every value another key.
seal_migrate(Name, Env, What) ->
    seal_admin(fun() ->
        Operation = case What of "wrap" -> wrap; "renew" -> renew end,
        seal_rows(fun() -> pg_migrate(pg_namespace(Name), {Operation, seal_root(Env)}) end)
    end).

seal_import(Name) ->
    seal_admin(fun() ->
        json:encode(#{rows => pg_migrate(pg_namespace(Name), import)})
    end).

%% Rows that do not open are an answer for the operator, and so is a key that is not the right one.
%% Nothing has changed then.
seal_rows(Fun) ->
    json:encode(try #{rows => Fun()}
                catch throw:{aiv_unreadable, Rows} -> #{unreadable => lists:sublist(Rows, 100)};
                      throw:{aiv_refused, Why} -> #{refused => Why} end).

seal_admin(Fun) ->
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    ok = logger:set_primary_config(level, none),
    try
        Output = Fun(),
        ok = file:write(standard_io, [Output, $\n])
    catch _:_ -> halt(74) end.
