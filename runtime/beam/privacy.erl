%% Local, private request pipe. The host owns authentication and release.
-module(aiv_entry).
-export([main/1]).
-include_lib("kernel/include/file.hrl").

main(["--protected", Name]) -> start(Name);
main(["--provision",Name]) -> provision(Name);
main(["--verify",Name]) -> seal_verify(Name);
main(["--key-check",Name]) -> seal_check(Name);
main(["--migrate",Name,What]) -> seal_migrate(Name,What);
main(_) -> halt(64).

start(Name) ->
    process_flag(sensitive, true),
    try
        true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
        true = os:unsetenv("AIV_TRACE"),
        ok = logger:set_primary_config(level, none),
        ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
        Path = os:getenv("AIV_IDENTITY_FILE"),
        true = os:unsetenv("AIV_IDENTITY_FILE"),
        absolute = filename:pathtype(Path),
        Source = {Path, effective_uid()},
        _ = identities(Source),
        Database = pg_open(Name),
        ok = seal_forget(),
        true = os:unsetenv("AIV_DATABASE_URL"),
        loop({Source, Database})
    catch throw:{aiv_storage_format, Message} ->
            io:format(standard_error, "Aiv ledger closed. ~s~n", [Message]),
            halt(74);
        throw:{aiv_refused, Why} -> seal_stops(seal_refusal(Why, Name));
        _:_ ->
        io:format(standard_error, "Aiv identity source or pipe unavailable.~n", []),
        halt(74)
    end.

loop(Source) ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Line} ->
            ok = file:write(standard_io, [decision(Line, Source), $\n]),
            loop(Source)
    end.

decision(Line, {Source, Database}) ->
    try
        true = byte_size(Line) =< 4096,
        #{<<"token">> := Token, <<"owner">> := Owner} = Input = decode(Line),
        2 = map_size(Input),
        hex(Token),
        identifier(Owner),
        Digest = binary:encode_hex(crypto:hash(sha256, Token), lowercase),
        Id = maps:get(Digest, identities(Source)),
        Id = Owner,
        {Revision, Address} = lookup(Database, Id),
        allowed = vote(binary:copy(Id), binary:copy(Owner), Address),
        %% A database read can block. Check revocation after it completes.
        {Revision, Address} = lookup(Database, Id),
        Id = maps:get(Digest, identities(Source)),
        json:encode(#{<<"email">> => Address})
    catch _:_ -> <<"{\"error\":\"denied\"}">> end.

lookup({postgres, Pool, Storage}, Id) ->
    {Version, #{<<"email">> := Address}} = pg_read(Pool, Storage, Id),
    {Version, binary:copy(Address)}.

%% Only the host can emit the response. A timeout, exception or mismatched
%% reply releases nothing, including any text returned by the operation.
vote(Id, Owner, Address) ->
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        Verdict = try '$entry':main({principal, Id}, {email, Owner, Address}) of
            {reply, Id, Owner, Address} -> allowed;
            _ -> denied
        catch _:_ -> denied end,
        exit(Verdict)
    end, [monitor, {max_heap_size, #{size => 262144, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, Result} -> Result
    after 1000 ->
        exit(Pid, kill),
        demonitor(Ref, [flush]),
        denied
    end.

identifier(Value) when is_binary(Value), byte_size(Value) =< 128 ->
    match = re:run(Value, <<"\\A[A-Za-z0-9._:-]+\\z">>, [{capture, none}]).

identities(Source) ->
    File = decode(snapshot(Source)),
    1 = map_size(File),
    Tokens = maps:get(<<"tokens">>, File),
    maps:foreach(fun(Digest, Id) ->
        hex(Digest),
        identifier(Id)
    end, Tokens),
    Tokens.

check_email(Address) when is_binary(Address), byte_size(Address) =< 1024 ->
    match = re:run(Address, <<"\\A[^@\\x00-\\x20\\x7f]+@[^@\\x00-\\x20\\x7f]+\\z">>,
                   [{capture, none}]).
