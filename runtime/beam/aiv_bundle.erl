%% Only service entry points are exposed by the delivered executable.
-module(aiv_bundle).
-export([main/1]).

main(Args) ->
    code:del_path("."),
    case Args of
        ["--check"] -> check();
        ["--postgres" | _] -> aiv_entry:main(Args);
        ["--protected", _] -> aiv_entry:main(Args);
        _ -> halt(64)
    end.

-ifdef(AIV_EMBEDDED_POSTGRES).
-define(CHECK_ERROR, "Embedded PostgreSQL service unavailable.\n").
driver_check(_) ->
    {ok, _} = application:ensure_all_started(ssl),
    {module, json} = code:ensure_loaded(json),
    ok.
-else.
-define(CHECK_ERROR, "Bundled Postgrex driver unavailable.\n").
driver_check(Archive) ->
    lists:foreach(fun({App,M}) ->
        Archive = filename:dirname(code:where_is_file(atom_to_list(App) ++ ".app")),
        Archive = filename:dirname(code:which(M))
    end, [{postgrex,'Elixir.Postgrex'}, {db_connection,'Elixir.DBConnection'},
          {decimal,'Elixir.Decimal'}, {jason,'Elixir.Jason'}, {telemetry,telemetry},
          {elixir,elixir}, {logger,'Elixir.Logger'}]),
    {ok, _} = application:ensure_all_started(postgrex),
    {module, 'Elixir.Postgrex'} = code:ensure_loaded('Elixir.Postgrex'),
    ok.
-endif.

%% No credentials, connection, listener or application decision needed.
check() ->
    try
        ok = logger:set_primary_config(level, none),
        Archive = filename:dirname(code:which(?MODULE)),
        Archive = filename:dirname(code:which(aiv_entry)),
        {module, aiv_entry} = code:ensure_loaded(aiv_entry),
        ok = driver_check(Archive),
        io:put_chars("OK\n")
    catch _:_ ->
        io:put_chars(standard_error, ?CHECK_ERROR),
        halt(74)
    end.
