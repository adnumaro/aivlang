decode(Bytes) ->
    {Input, _, Rest} = json:decode(Bytes, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun(Key, Value, Acc) ->
            false = maps:is_key(Key, Acc),
            Acc#{Key => Value}
        end,
        object_finish => fun(M, Prev) -> {M, Prev} end,
        %% No integer of a record needs more digits and a sign. Refuse a longer
        %% one before anything has to write it back.
        integer => fun(Digits) when byte_size(Digits) =< 2468 -> binary_to_integer(Digits) end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    Input.

hex(Value) when is_binary(Value), byte_size(Value) =:= 64 ->
    match = re:run(Value, <<"\\A[0-9a-f]{64}\\z">>, [{capture, none}]).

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
snapshot(Source) -> snapshot(Source, snapshot_stamp(Source)).

%% Checking the owner, the mode and the parents costs little. Whoever keeps
%% what a file said has to repeat it for each use.
snapshot_stamp({Path, Uid}) ->
    directories(filename:dirname(Path)),
    {ok, Before} = file:read_link_info(Path, [{time, posix}]),
    #file_info{type = regular, uid = Uid, mode = Mode, size = Size, links = 1} = Before,
    8#600 = Mode band 8#7777,
    true = Size > 0 andalso Size =< 1048576,
    stamp(Before).

snapshot({Path, _}, #file_info{size = Size} = Stamp) ->
    {ok, Handle} = file:open(Path, [read, binary, raw]),
    try
        {ok, Opened} = file:read_file_info(Handle, [{time, posix}]),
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
