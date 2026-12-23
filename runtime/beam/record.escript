#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Make one live exchange of an approved call and write down what the provider
%% sent. The Kit writes the same aiv_outbound.erl that it packages, so the
%% address rules, the TLS checks, the request and the framing of the reply are
%% the host's own. Only the last step differs: the reply is kept and not
%% decoded. The request leaves once. Nothing here repeats it.
main([]) ->
    code:del_path("."),
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    ok = logger:set_primary_config(level, none),
    {ok, File} = file:read_file("request.json"),
    #{<<"call">> := Call, <<"inputs">> := Inputs} = json:decode(File),
    #{timeout := Timeout, secret := Env} = Plan = M:plan(binary_to_list(Call)),
    Secret = case Env of none -> none; _ -> M:out_secret(Env) end,
    Roots = try M:out_roots(os:getenv("AIV_OUTBOUND_CA_FILE")) catch _:_ -> [] end,
    Parent = self(),
    %% The Kit holds the other end of this pipe and never writes. It closes when
    %% the Kit ends, and then nobody is there to keep the reply.
    Kit = open_port({fd, 0, 0}, [in, eof]),
    Heap = #{size => 268435456 div erlang:system_info(wordsize), kill => true,
             error_logger => false, include_shared_binaries => true},
    {Pid, Monitor} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        exit({done, exchange(M, Plan, values(Plan, Inputs), Secret, Roots, fun() -> Parent ! sent end)})
    end, [monitor, {max_heap_size, Heap}]),
    Result = receive
        {'DOWN', Monitor, process, Pid, {done, Found}} -> Found;
        {'DOWN', Monitor, process, Pid, _} -> late(unreachable);
        {Kit, eof} -> halt(70)
    after Timeout -> exit(Pid, kill), late(timeout)
    end,
    ok = file:write_file("results.json", json:encode(Result), [exclusive]).

%% Once the request left, the provider may have acted on it.
late(Reason) ->
    receive sent -> #{unknown => Reason} after 0 -> #{unsent => Reason} end.

exchange(M, Plan, Values, Secret, Roots, Sent) ->
    try M:out_open(Plan, Values, Secret, Roots) of
        {Socket, Request} ->
            Bytes = iolist_to_binary(Request),
            Sent(),
            try reply(M, Plan, Socket, Bytes, Secret)
            catch throw:Cause -> #{unknown => Cause}; _:_ -> #{unknown => unexpected} end
    catch throw:Reason -> #{unsent => Reason}; _:_ -> #{unsent => denied} end.

reply(M, #{max := Max, keep := Keep, fixed := Fixed, headers := Sent}, Socket, Request, Secret) ->
    ok = M:out_ok(ssl:send(Socket, Request)),
    {Status, Headers} = M:out_head(Socket, 64),
    Body = M:out_body(Socket, Headers, Max),
    Names = lists:usort([Name || {Name, _} <- Headers]),
    %% shortcut: a sample holds one value for each name. Keep a list when a
    %% provider repeats a header that a contract keeps.
    Kept = maps:from_list([{Name, Value} || {Name, Value} <- Headers, lists:member(Name, Keep)]),
    %% A provider that reflects the credential must not bring it into the tree,
    %% also when JSON escapes hide it.
    Plain = try iolist_to_binary(json:encode(json:decode(Body))) catch _:_ -> <<>> end,
    Free = lists:all(fun(Text) -> M:out_free(Text, Secret) end, [Body, Plain | maps:values(Kept)]),
    Text = unicode:characters_to_binary(Body) =:= Body,
    case {Free, Text} of
        {false, _} -> #{reflected => true};
        {_, false} -> #{binary => true};
        _ -> #{status => Status, headers => Kept, names => Names, body => Body,
               at => list_to_binary(calendar:system_time_to_rfc3339(erlang:system_time(second), [{offset, "Z"}])),
               request => request(Request, Fixed, [Name || {Name, _} <- Sent])}
    end.

%% What left, without the lines that belong to the host.
request(Bytes, Fixed, Inputs) ->
    [Head, Body] = binary:split(Bytes, <<"\r\n\r\n">>),
    [Line | Lines] = binary:split(Head, <<"\r\n">>, [global]),
    [Method, Path, _] = binary:split(Line, <<" ">>, [global]),
    Constant = [hd(string:split(Text, ": ")) || Text <- Fixed],
    Stated = [iolist_to_binary(Name) || Name <- Inputs ++ Constant],
    Headers = maps:from_list([{Name, Value}
        || Text <- Lines, [Name, Value] <- [binary:split(Text, <<": ">>)], lists:member(Name, Stated)]),
    #{method => Method, path => Path, headers => Headers, body => Body}.

%% The Kit checked each input. A closed set arrives as its text.
values(#{body := {_, Fields}}, Inputs) ->
    Sets = #{I => Pairs || {_, {set, Pairs}, I} <- Fields},
    [case Sets of
         #{I := Pairs} -> element(2, lists:keyfind(Value, 1, Pairs));
         _ -> Value
     end || {I, Value} <- lists:enumerate(Inputs)].
