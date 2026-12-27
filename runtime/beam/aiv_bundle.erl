%% Only service entry points are exposed by the delivered executable.
-module(aiv_bundle).
-export([main/1]).

main(Args) ->
    code:del_path("."),
    case Args of
        ["--check"] -> check();
        ["--postgres" | _] -> aiv_entry:main(Args);
        ["--protected", _] -> aiv_entry:main(Args);
        ["--site" | _] -> aiv_entry:main(Args);
        _ -> halt(64)
    end.

%% No credentials, connection, listener or application decision needed.
check() ->
    try
        ok = logger:set_primary_config(level, none),
        Archive = filename:dirname(code:which(?MODULE)),
        Archive = filename:dirname(code:which(aiv_entry)),
        {module, aiv_entry} = code:ensure_loaded(aiv_entry),
        {ok, _} = application:ensure_all_started(ssl),
        {module, json} = code:ensure_loaded(json),
        io:put_chars("OK\n")
    catch _:_ ->
        io:put_chars(standard_error, "This service cannot start under this Erlang/OTP installation.\n"),
        halt(74)
    end.
