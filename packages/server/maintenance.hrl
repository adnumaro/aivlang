%% These maintenance commands check storage without starting a listener or calling the voter.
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
            case seal_unwrap(seal_root(Env), Scope, aiv_shape(), [binary:decode_hex(Hex) || Hex <- Row]) of
                [_ | _] = Keys -> #{proof := Proof} = Seal = seal_keys(Scope, aiv_shape(), Keys), {#{proof => Proof}, Seal};
                Why -> {#{refused => Why}, none}
            end
    end.

seal_verify(Name) ->
    seal_admin(fun() ->
        seal_rows(fun() -> #{rows => pg_verify(pg_namespace(Name))} end)
    end).

%% Another root. `wrap` leaves everything else as it is, and `renew` gives every value another key. Then
%% the old row of the service, which opens every version of before, has to leave the file too.
seal_migrate(Name, Env, What) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        case What of
            "wrap" -> seal_rows(fun() -> #{rows => pg_migrate(Ns, {wrap, seal_root(Env)})} end);
            "renew" -> seal_rows(fun() ->
                Rows = pg_migrate(Ns, {renew, seal_root(Env)}),
                #{rows => Rows, waited => pg_compact(pg_connect("AIV_ADMIN_DATABASE_URL"), pg_schema(Ns))}
            end)
        end
    end).

%% Other answers about whom the records are. `Expect` is how many values may go with that, or nothing.
seal_answers(Name, Expect) ->
    seal_admin(fun() ->
        seal_rows(fun() ->
            Most = case Expect of [] -> none; _ -> list_to_integer(Expect) end,
            pg_migrate(pg_namespace(Name), fun(Conn, Ns, Schema) -> people_answers(Conn, Ns, Schema, Most) end)
        end)
    end).

%% Rows that do not open are an answer for the operator, and so is a key that is not the right one.
%% Nothing has changed then.
seal_rows(Fun) ->
    json:encode(try Fun()
                catch throw:{aiv_unreadable, Rows} -> #{unreadable => lists:sublist(Rows, 100)};
                      throw:{aiv_refused, {Why, More}} -> #{refused => Why, more => More};
                      throw:{aiv_refused, Why} -> #{refused => Why} end).

seal_admin(Fun) ->
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    ok = logger:set_primary_config(level, none),
    try
        Output = Fun(),
        ok = file:write(standard_io, [Output, $\n])
    catch _:_ -> halt(74) end.

%% ---- what operators have activated ----

-ifdef(AIV_GATED).
%% The table `activations` has a row for each number that the contract has had. The seal is bound to
%% the number and to the time. No login of the service reaches the table, and nothing deletes a row.
%%
%%   text          JSON, deflated
%%   digest        what the contract got: of the forms, or of the file of the people. It is empty if
%%                 somebody closed the service
%%   approved_by   whose approvals of the forms counted
%%   forms         a digest of the lines
%%   lines         what a review shows of the forms, unless the row before has the same ones
%%
%% The time is the one of PostgreSQL, because an operator can activate from any computer.
-define(ACTIVATION, "epoch, pg_catalog.timestamptz_send(at), sealed").

%% The row for the Kit, which has no key and writes it together with the contract.
activation_row(Name, Epoch) ->
    seal_admin(fun() ->
        Given = activation_given(),
        {ok, [At, Sealed]} = activation_open(Name, fun(Conn, Schema, Seal) ->
            activation_seal(Conn, Schema, Seal, list_to_integer(Epoch) + 1, Given)
        end),
        json:encode(#{at => At, sealed => binary:encode_hex(Sealed)})
    end).

%% Each row on a line of its own, the oldest first. One that does not open has its number alone.
activation_list(Name) ->
    seal_admin(fun() ->
        {ok, ok} = activation_open(Name, fun(Conn, Schema, Seal) ->
            activation_walk(Conn, Schema, 0, fun([Number, <<At:64/signed>>, _] = Row, ok) ->
                Own = case activation_text(Seal, Row) of
                    error -> #{};
                    Text -> (activation_read(Text))#{at => activation_time(At)}
                end,
                file:write(standard_io, [json:encode(Own#{epoch => Number}), $\n])
            end, ok)
        end),
        <<>>
    end).

%% What an operator asks of the tables, in one snapshot and only if every one is as the Kit made it.
activation_open(Name, Fun) -> activation_open(Name, "AIV_ADMIN_DATABASE_URL", Fun).
activation_open(Name, Env, Fun) ->
    Ns = pg_namespace(Name),
    pg_transaction(pg_connect(Env), fun(Conn) ->
        pg_snapshot(Conn, pg_schema(Ns)),
        pg_audit(Conn, Ns),
        {Schema, Seal} = pg_storage(Conn, Ns),
        _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
        Fun(Conn, Schema, Seal)
    end, [{timeout, infinity}]).

%% What the Kit knows and this program does not, as a line of the input.
activation_given() ->
    {ok, Line} = file:read_line(standard_io),
    json:decode(Line).

activation_seal(Conn, Schema, Seal, Number, Given) ->
    #{rows := Last} = pg_query(Conn, <<
        "SELECT " ?ACTIVATION " FROM ", Schema/binary, ".activations ORDER BY epoch DESC LIMIT 1"
    >>, []),
    %% After a row that does not open the lines stand here again.
    Before = case [activation_text(Seal, Row) || Row <- Last] of
        [Text] when is_binary(Text) -> maps:get(<<"forms">>, activation_read(Text));
        _ -> <<>>
    end,
    Forms = case Given of
        #{<<"lines">> := Lines} -> binary:encode_hex(crypto:hash(sha256, seal_bound(seal_form(Lines))), lowercase);
        _ -> Before
    end,
    Own = case Forms of Before -> maps:remove(<<"lines">>, Given); _ -> Given end,
    #{rows := [[<<At:64/signed>> = Time]]} = pg_query(Conn, <<
        "SELECT pg_catalog.timestamptz_send(pg_catalog.clock_timestamp())"
    >>, []),
    [At, activation_sealed(Seal, Number, Time, zlib:zip(json:encode(Own#{<<"forms">> => Forms})))].

%% The same for a program that changes the contract itself.
activation_store(Conn, Schema, Seal, Number, Given) ->
    [At, Sealed] = activation_seal(Conn, Schema, Seal, Number, Given),
    #{num_rows := 1} = pg_query(Conn, <<
        "INSERT INTO ", Schema/binary, ".activations (epoch, at, sealed) "
        "VALUES ($1, timestamptz '2000-01-01 00:00:00+00' + $2::bigint * interval '1 microsecond', $3)"
    >>, [Number, At, Sealed]),
    ok.

%% The lines of the forms that were active last, also if the service is closed by now. A row
%% without them has those of the row before. Empty if nobody has activated any.
activation_lines(Conn, Schema, Seal) -> activation_lines(Conn, Schema, Seal, 9223372036854775807).
activation_lines(Conn, Schema, Seal, Below) ->
    case pg_cached(Conn, <<"aiv_activation_lines">>, <<
        "SELECT " ?ACTIVATION " FROM ", Schema/binary, ".activations WHERE epoch<$1 ORDER BY epoch DESC LIMIT 1"
    >>, [Below]) of
        #{rows := []} -> [];
        #{rows := [[Number | _] = Row]} ->
            Own = case activation_text(Seal, Row) of error -> #{}; Text -> activation_read(Text) end,
            case Own of
                #{<<"lines">> := Lines} -> Lines;
                _ -> activation_lines(Conn, Schema, Seal, Number)
            end
    end.

activation_sealed(Seal, Number, Time, Text) -> seal_row(Seal, <<"activation">>, [<<Number:64>>, Time], Text).
activation_text(Seal, [Number, Time, Sealed]) -> seal_row_open(Seal, <<"activation">>, [<<Number:64>>, Time], Sealed).
activation_read(Text) -> json:decode(zlib:unzip(Text)).

%% PostgreSQL keeps a time as microseconds since 2000.
activation_time(At) ->
    list_to_binary(calendar:system_time_to_rfc3339(At div 1000000 + 946684800, [{offset, "Z"}, {time_designator, $\s}])).

activation_walk(Conn, Schema, After, Visit, Acc) ->
    case pg_cached(Conn, <<"aiv_activations">>, <<
        "SELECT " ?ACTIVATION " FROM ", Schema/binary, ".activations WHERE epoch>$1 ORDER BY epoch LIMIT 16"
    >>, [After]) of
        #{rows := []} -> Acc;
        #{rows := Rows} -> activation_walk(Conn, Schema, hd(lists:last(Rows)), Visit, lists:foldl(Visit, Acc, Rows))
    end.

%% After a leak every row gets the new key. Those that do not open come back by their names.
activation_renew(Conn, Schema, Old, New) ->
    activation_walk(Conn, Schema, 0, fun([Number, Time, _] = Row, Bad) ->
        case activation_text(Old, Row) of
            error -> Bad ++ [<<"activations WHERE epoch='", (integer_to_binary(Number))/binary, "'">>];
            Text ->
                #{num_rows := 1} = pg_cached(Conn, <<"aiv_activation">>, <<
                    "UPDATE ", Schema/binary, ".activations SET sealed=$2 WHERE epoch=$1"
                >>, [Number, activation_sealed(New, Number, Time, Text)]),
                Bad
        end
    end, []).
-else.
activation_renew(_, _, _, _) -> [].
-endif.
