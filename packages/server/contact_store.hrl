%% The provisioning command is a separate, trusted input path. It accepts
%% one write envelope, never a lookup. It never evaluates user code.
-define(MAX_FRAME, 1048576).

parse(Bytes) when byte_size(Bytes) =< ?MAX_FRAME ->
    #{<<"id">> := Request, <<"key">> := Owner, <<"version">> := V,
      <<"value">> := #{<<"email">> := Email} = Value} = Command = decode(Bytes),
    4 = map_size(Command),
    1 = map_size(Value),
    identifier(Request),
    identifier(Owner),
    true = is_integer(V) andalso V >= 0 andalso V < 9223372036854775807,
    check_email(Email),
    {write, Command}.

provision(Name) ->
    process_flag(sensitive, true),
    seal_admin(fun() ->
        {ok, Bytes} = file:read_line(standard_io),
        eof = file:read_line(standard_io),
        {write, Command} = parse(Bytes),
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Seal = pg_keys(Ns, aiv_storage()),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, Version} = 'Elixir.Postgrex':transaction(Pool, fun(Conn) ->
            pg_query(Conn, <<"LOCK TABLE ", Schema/binary, ".contract IN ACCESS SHARE MODE">>, []),
            pg_audit(Conn, Ns),
            pg_contract(Conn, Schema, Seal, <<"read committed">>),
            provision_one(Conn, {Schema, Seal}, Command, Bytes)
        end, [{timeout, 5000}]),
        json:encode(#{ok => true, version => Version})
    end).

provision_one(Conn, Storage, #{<<"id">> := Id, <<"key">> := Key,
                              <<"version">> := V} = Command, Bytes) ->
    case pg_prior(Conn, Storage, Id, Key) of
        Command -> V + 1;
        none ->
            {V, _} = pg_row(Conn, Storage, Key),
            ok = pg_insert(Conn, Storage, Command, Bytes),
            V + 1
    end.
