%% Local, private request pipe. The host owns authentication and release.
-module(aiv_entry).
-export([main/1]).
-include_lib("kernel/include/file.hrl").

main(["--protected", Name]) -> start(Name);
main(["--provision",Name]) -> provision(Name);
main(["--verify",Name]) -> seal_verify(Name);
main(["--key-check",Name]) -> seal_check(Name);
main(["--migrate",Name,Cipher,Id,Env]) -> seal_migrate(Name,Cipher,Id,Env);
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
        {_, _, Env, _} = aiv_storage(),
        true = os:unsetenv(Env),
        true = os:unsetenv("AIV_DATABASE_URL"),
        loop({Source, Database})
    catch _:_ ->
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

decode(Bytes) ->
    {Input, _, Rest} = json:decode(Bytes, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun(Key, Value, Acc) ->
            false = maps:is_key(Key, Acc),
            Acc#{Key => Value}
        end,
        object_finish => fun(M, Prev) -> {M, Prev} end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    Input.

hex(Value) when is_binary(Value), byte_size(Value) =:= 64 ->
    match = re:run(Value, <<"\\A[0-9a-f]{64}\\z">>, [{capture, none}]).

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

%% OTP has no direct effective UID query. Run the fixed system executable
%% once with an empty environment, no shell and no caller arguments.
effective_uid() ->
    {unix, _} = os:type(),
    Clear = [{Name, false} || {Name, _} <- os:env()],
    Port = open_port({spawn_executable, "/usr/bin/id"},
                     [{args, ["-u"]}, {env, Clear}, {line, 32}, exit_status, stderr_to_stdout]),
    receive
        {Port, {data, {eol, Digits}}} ->
            receive
                {Port, {exit_status, 0}} -> list_to_integer(Digits)
            after 3000 -> error(uid) end
    after 3000 -> error(uid) end.

%% Replace the directory file atomically. Check the named file and the
%% opened descriptor before decoding. The operator controls the parent path.
snapshot({Path, Uid}) ->
    directories(filename:dirname(Path)),
    {ok, Before} = file:read_link_info(Path, [{time, posix}]),
    #file_info{type = regular, uid = Uid, mode = Mode, size = Size, links = 1} = Before,
    8#600 = Mode band 8#7777,
    true = Size > 0 andalso Size =< 1048576,
    {ok, Handle} = file:open(Path, [read, binary, raw]),
    try
        {ok, Opened} = file:read_file_info(Handle, [{time, posix}]),
        Stamp = stamp(Before),
        Stamp = stamp(Opened),
        {ok, Bytes} = file:read(Handle, Size + 1),
        Size = byte_size(Bytes),
        {ok, After} = file:read_link_info(Path, [{time, posix}]),
        Stamp = stamp(After),
        Bytes
    after ok = file:close(Handle) end.

stamp(Info) -> Info#file_info{atime = undefined, access = undefined}.

directories("/") -> ok;
directories(Path) ->
    directories(filename:dirname(Path)),
    case file:read_link_info(Path) of
        {ok, #file_info{type = directory}} -> ok;
        %% macOS uses root-owned aliases for its temporary directories.
        {ok, #file_info{type = symlink, uid = 0}} when Path =:= "/tmp"; Path =:= "/var" ->
            {unix, darwin} = os:type(),
            Target = "private" ++ Path,
            {ok, Target} = file:read_link(Path),
            directories("/" ++ Target)
    end.
