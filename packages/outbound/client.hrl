%% Restricted HTTPS client. The Kit generates one plan per approved call and
%% exports a function for it. No Aiv value selects a host, method or credential.

%% The vault reads every approved credential and the trusted roots once, before
%% any application code runs, and removes each credential from the environment.
%% It never answers with one. It starts each exchange itself, so a credential
%% only travels to the host of its own plan. Without a vault every call is
%% Unsent.
out_start(Envs, Plan) ->
    case whereis(aiv_outbound) of
        undefined ->
            Starter = self(),
            {Pid, Monitor} = spawn_monitor(fun() ->
                process_flag(sensitive, true),
                true = register(aiv_outbound, self()),
                Secrets = maps:from_list([{Env, out_secret(Env)} || Env <- Envs]),
                Roots = try out_roots(os:getenv("AIV_OUTBOUND_CA_FILE")) catch _:_ -> [] end,
                Starter ! {self(), started},
                out_vault(Secrets#{none => none}, Roots, Plan)
            end),
            receive
                {Pid, started} -> erlang:demonitor(Monitor, [flush]), ok;
                {'DOWN', Monitor, process, Pid, _} -> ok
            end;
        _ -> ok
    end.

out_vault(Secrets, Roots, Plan) ->
    receive
        {Ref, Caller, Call, Args} when is_reference(Ref), is_pid(Caller) ->
            Caller ! try
                #{timeout := Timeout, secret := Env} = Approved = Plan(Call),
                {Ref, out_worker(Ref, Caller, Approved, Args, maps:get(Env, Secrets), Roots), Timeout}
            catch _:_ -> {Ref, denied} end;
        _ -> ok
    end,
    out_vault(Secrets, Roots, Plan).

%% The caller monitors the worker before it lets it start.
out_worker(Ref, Caller, #{timeout := Timeout} = Plan, Args, Secret, Roots) ->
    spawn(fun() ->
        process_flag(sensitive, true),
        receive {Ref, start} -> ok after Timeout -> exit(expired) end,
        put(out_tell, fun(Outcome, Heard) -> Caller ! {Ref, heard, Outcome, Heard} end),
        exit({Ref, out_exchange(Plan, Args, Secret, Roots, fun() ->
            Caller ! {Ref, ready},
            receive {Ref, send} -> ok after Timeout -> exit(expired) end
        end)})
    end).

%% The caller holds the clock and the right to send. Commit runs once, after
%% the peer is verified and before any application byte leaves. A queue records
%% there that sending starts. Nothing here ever repeats a request. The result
%% has two parts: the outcome, and what was heard of a reply, for a queue whose
%% program cannot use it. That is none, {Status, cut} or {Status, Size, Hash,
%% Text}. A program that calls directly passes `direct` and gets the first.
out_call(Call, Args, Commit) ->
    ok = logger:set_primary_config(level, none),
    Ref = make_ref(),
    case whereis(aiv_outbound) of
        undefined -> {{unsent, denied}, none};
        Vault ->
            Vault ! {Ref, self(), Call, Args},
            receive
                {Ref, Pid, Timeout} ->
                    Limit = erlang:monotonic_time(millisecond) + Timeout,
                    Monitor = monitor(process, Pid),
                    Pid ! {Ref, start},
                    Result = out_wait(Ref, Pid, Monitor, Limit, Commit, {{unsent, unreachable}, none}),
                    receive {Ref, ready} -> ok after 0 -> ok end,
                    Result;
                {Ref, denied} -> {{unsent, denied}, none}
            after 5000 -> {{unsent, denied}, none}
            end
    end.

out_wait(Ref, Pid, Monitor, Limit, Commit, Late) ->
    receive
        {Ref, ready} ->
            case Commit =:= direct orelse Commit() of
                true ->
                    Pid ! {Ref, send},
                    out_wait(Ref, Pid, Monitor, Limit, Commit, {{unknown, timeout, []}, none});
                false -> out_stop(Ref, Pid, Monitor, {{unsent, denied}, none})
            end;
        %% The outcome is certain before the body has come. Only a queue waits.
        {Ref, heard, Outcome, _} when Commit =:= direct, Outcome =/= none ->
            out_stop(Ref, Pid, Monitor, {Outcome, none});
        {Ref, heard, Outcome, Heard} ->
            out_wait(Ref, Pid, Monitor, Limit, Commit, out_hears(Outcome, Heard, Late));
        {'DOWN', Monitor, process, Pid, Reason} ->
            out_result(Ref, Reason, setelement(1, Late, {unknown, interrupted, []}))
    after max(0, Limit - erlang:monotonic_time(millisecond)) ->
        out_stop(Ref, Pid, Monitor, Late)
    end.

out_stop(Ref, Pid, Monitor, Late) ->
    exit(Pid, kill),
    receive {'DOWN', Monitor, process, Pid, Reason} -> out_result(Ref, Reason, out_last(Ref, Late)) end.

%% What the worker said before it was stopped is in the mailbox by now.
out_last(Ref, Late) ->
    receive {Ref, heard, Outcome, Heard} -> out_last(Ref, out_hears(Outcome, Heard, Late))
    after 0 -> Late end.

out_hears(none, Heard, {Outcome, _}) -> {Outcome, Heard};
out_hears(Outcome, Heard, _) -> {Outcome, Heard}.

out_result(Ref, {Ref, Result}, {_, Heard}) -> {Result, Heard};
out_result(_, _, Late) -> Late.

%% Before the permit every failure is Unsent. After it, only a response that
%% matches the declaration is an answer. The rest is Unknown.
out_exchange(Plan, Args, Secret, Roots, Permit) ->
    try out_open(Plan, Args, Secret, Roots) of
        {Socket, Request} ->
            ok = Permit(),
            out_answer(Plan, Socket, Request, Secret)
    catch throw:Reason -> {unsent, Reason}; _:_ -> {unsent, denied} end.

%% `aivk check` enters here too, with the bytes of a recorded reply in place
%% of the connection. A sample and a live reply are read by the same code.
out_answer(Plan, Socket, Request, Secret) ->
    try out_reply(Plan, Socket, Request, Secret)
    catch throw:Cause -> {unknown, Cause, []}; _:_ -> {unknown, unexpected, []} end.

out_open(#{host := Host, port := Port, loopback := Loopback} = Plan, Args, Secret, [_ | _] = Roots) ->
    true = Secret =/= denied,
    Request = out_request(Plan, list_to_tuple(Args), Secret),
    {ok, _} = application:ensure_all_started(ssl),
    Options = [
        binary, {active, false}, {packet, http_bin}, {packet_size, 8192},
        {verify, verify_peer}, {cacerts, Roots},
        {server_name_indication, Host},
        {customize_hostname_check,
         [{match_fun, public_key:pkix_verify_hostname_match_fun(https)}]},
        {versions, ['tlsv1.3', 'tlsv1.2']}, {reuse_sessions, false}, {log_level, none}
    ],
    %% Connect to the address that was checked. A second lookup could differ.
    case ssl:connect(out_address(Host, Loopback), Port, Options, infinity) of
        {ok, Socket} -> {Socket, Request};
        {error, {tls_alert, _}} -> throw(tls);
        {error, _} -> throw(unreachable)
    end.

%% The system roots, or only the roots in an operator-controlled PEM file.
out_roots(false) -> [_ | _] = public_key:cacerts_get();
out_roots(Path) ->
    absolute = filename:pathtype(Path),
    {ok, Pem} = file:read_file(Path),
    [_ | _] = [Der || {'Certificate', Der, not_encrypted} <- public_key:pem_decode(Pem)].

%% One private answer refuses the name, even beside a public one.
%% shortcut: IPv4 only, add AAAA with its own ranges when a destination needs it.
%% A question about another name would already tell a resolver something.
out_address(Host, true) when Host =/= "localhost" -> throw(denied);
out_address(Host, Loopback) ->
    case inet:getaddrs(Host, inet) of
        {ok, [First | _] = All} ->
            case lists:all(fun(Address) -> out_allowed(Address, Loopback) end, All) of
                true -> First;
                false -> throw(denied)
            end;
        {error, _} -> throw(unreachable)
    end.

%% A test destination reaches loopback and nothing else.
out_allowed({127, _, _, _}, Loopback) -> Loopback;
out_allowed(Address, Loopback) -> not Loopback andalso out_public(Address).

%% IANA IPv4 special-purpose registry. Cloud metadata uses link-local addresses.
out_public({0, _, _, _}) -> false;
out_public({10, _, _, _}) -> false;
out_public({100, B, _, _}) when B >= 64, B =< 127 -> false;
out_public({169, 254, _, _}) -> false;
out_public({172, B, _, _}) when B >= 16, B =< 31 -> false;
out_public({192, 0, C, _}) when C =:= 0; C =:= 2 -> false;
out_public({192, 88, 99, _}) -> false;
out_public({192, 168, _, _}) -> false;
out_public({198, B, _, _}) when B =:= 18; B =:= 19 -> false;
out_public({198, 51, 100, _}) -> false;
out_public({203, 0, 113, _}) -> false;
out_public({A, _, _, _}) -> A < 224.

%% Exclude the characters that JSON escapes, so a reflected credential keeps
%% its spelling when the reply is decoded. A missing or malformed credential
%% denies every call that needs it.
out_secret(Env) ->
    try
        Secret = list_to_binary(os:getenv(Env)),
        match = re:run(Secret, <<"\\A[!#-\\[\\]-~]{8,4096}\\z">>, [{capture, none}]),
        Secret
    catch _:_ -> denied
    after os:unsetenv(Env)
    end.

out_request(#{host := Host, port := Port, method := Method, path := Path, fixed := Fixed,
              headers := Headers, body := {Encoding, Fields}}, Values, Secret) ->
    Authority = case Port of 443 -> Host; _ -> [Host, $:, integer_to_list(Port)] end,
    {Type, Body} = out_encode(Encoding, [{Keys, out_wire(Kind, element(I, Values))}
                                         || {Keys, Kind, I} <- Fields]),
    true = byte_size(Body) =< 1048576,
    [Method, " ", out_path(Path, Values), " HTTP/1.1\r\nHost: ", Authority,
     "\r\nConnection: close\r\nAccept: application/json\r\n", Fixed,
     case Secret of none -> []; _ -> ["Authorization: Bearer ", Secret, "\r\n"] end,
     [[Name, ": ", out_header(element(I, Values)), "\r\n"] || {Name, I} <- Headers],
     case Body of
         <<>> when Method =:= "GET"; Method =:= "DELETE" -> [];
         <<>> -> "Content-Length: 0\r\n";
         _ -> ["Content-Type: ", Type, "\r\nContent-Length: ",
               integer_to_list(byte_size(Body)), "\r\n"]
     end, "\r\n", Body].

out_encode(_, []) -> {none, <<>>};
out_encode(json, Fields) ->
    Nested = lists:foldl(fun({Keys, Value}, Acc) -> out_nest(Keys, Value, Acc) end, #{}, Fields),
    {"application/json", iolist_to_binary(json:encode(Nested))};
%% metadata.order becomes metadata[order].
out_encode(form, Fields) ->
    Body = uri_string:compose_query([{iolist_to_binary([Key | [[$[, K, $]] || K <- Keys]]), out_text(Value)}
                                     || {[Key | Keys], Value} <- Fields]),
    true = is_binary(Body),
    {"application/x-www-form-urlencoded", Body}.

out_nest([Key], Value, Acc) -> Acc#{Key => Value};
out_nest([Key | Keys], Value, Acc) -> Acc#{Key => out_nest(Keys, Value, maps:get(Key, Acc, #{}))}.

out_wire({set, Pairs}, Value) -> {Wire, _} = lists:keyfind(Value, 2, Pairs), Wire;
out_wire(_, Value) -> Value.

out_text(Value) when is_integer(Value) -> integer_to_binary(Value);
out_text(Value) when is_boolean(Value) -> atom_to_binary(Value);
out_text(Value) -> Value.

%% An empty segment, . and .. lead to another path. The value of a parameter,
%% which stands after the ?, leads nowhere.
out_path(Path, Values) ->
    {Pieces, _} = lists:mapfoldl(fun
        (I, Query) when is_integer(I) -> {out_piece(element(I, Values), Query), Query};
        (Text, Query) -> {Text, Query orelse lists:member($?, Text)}
    end, false, Path),
    Pieces.

out_piece(Value, Query) when byte_size(Value) =< 256 ->
    true = Query orelse not lists:member(Value, [<<>>, <<".">>, <<"..">>]),
    uri_string:quote(Value).

out_header(Value) ->
    match = re:run(Value, <<"\\A[!-~]([ -~]{0,254}[!-~])?\\z">>, [{capture, none}]),
    Value.

out_reply(#{max := Max, keep := Keep, accept := Accept, refuse := Refuse} = Plan, Socket, Request, Secret) ->
    ok = out_ok(ssl:send(Socket, Request)),
    {Status, Headers} = out_head(Socket, 64),
    Kept = [{Name, Value} || Name <- Keep, {Key, Value} <- Headers, Key =:= Name,
                             out_visible(Value, Secret)],
    try
        out_heard(none, {Status, cut}),
        Read = fun(Outcome) ->
            Body = out_body(Socket, Headers, Max),
            out_heard(Outcome, {Status, byte_size(Body), crypto:hash(sha256, Body), out_shown(Body, Secret)}),
            Body
        end,
        Answer = fun(Type) -> out_field(Type, out_json(Read(none)), Secret) end,
        case {lists:member(Status, Accept), lists:member(Status, Refuse)} of
            {true, _} -> {answered, Answer(maps:get(reply, Plan)), Kept};
            {_, true} -> {refused, Status, Answer(maps:get(error, Plan)), Kept};
            %% This includes every redirect. Its location is never read.
            _ ->
                Outcome = {unknown, {status, Status}, Kept},
                out_heard(Outcome, {Status, cut}),
                _ = try Read(Outcome) catch _:_ -> none end,
                Outcome
        end
    catch throw:Cause -> {unknown, Cause, Kept}; _:_ -> {unknown, unexpected, Kept} end.

%% `aivk check` reads a sample with this code and has nobody to tell.
out_heard(Outcome, Heard) ->
    case get(out_tell) of undefined -> ok; Tell -> Tell(Outcome, Heard), ok end.

%% The text of a reply for a person, up to 1 KiB. It stays out if it is no text
%% or if the credential is in it.
out_shown(Body, Secret) ->
    case out_free(Body, Secret) of
        false -> hidden;
        true ->
            case unicode:characters_to_binary(binary:part(Body, 0, min(1024, byte_size(Body)))) of
                {incomplete, Text, _} -> Text;
                {error, _, _} -> hidden;
                Text -> Text
            end
    end.

out_visible(Value, Secret) ->
    re:run(Value, <<"\\A[!-~]([ -~]{0,254}[!-~])?\\z">>, [{capture, none}]) =:= match
        andalso out_free(Value, Secret).

%% The credential as it is, and as escapes in the raw text can spell it. That
%% does not depend on what a decoder makes of the text, so a repeated key or a
%% second value hides nothing. A copy that the provider changed in any other
%% way is not recognised.
out_free(_, none) -> true;
out_free(Value, Secret) ->
    binary:match(Value, Secret) =:= nomatch andalso binary:match(out_bare(Value, <<>>), Secret) =:= nomatch.

%% Replace each \uXXXX by its character and drop every other backslash. A
%% credential has none. An escape can spell the backslash of the next one.
out_bare(<<$\\, Rest/binary>>, Bare) -> out_escaped(Rest, Bare);
out_bare(<<Byte, Rest/binary>>, Bare) -> out_bare(Rest, <<Bare/binary, Byte>>);
out_bare(<<>>, Bare) -> Bare.

out_escaped(<<$\\, Rest/binary>>, Bare) -> out_escaped(Rest, Bare);
out_escaped(<<$u, Hex:4/binary, Rest/binary>> = Text, Bare) ->
    case try binary_to_integer(Hex, 16) catch _:_ -> none end of
        none -> <<$u, Plain/binary>> = Text, out_bare(Plain, <<Bare/binary, $u>>);
        $\\ -> out_escaped(Rest, Bare);
        Code when Code >= 0, Code < 128 -> out_bare(Rest, <<Bare/binary, Code>>);
        _ -> out_bare(Rest, <<Bare/binary, $?>>)
    end;
out_escaped(<<Byte, Rest/binary>>, Bare) -> out_bare(Rest, <<Bare/binary, Byte>>);
out_escaped(<<>>, Bare) -> Bare.

out_ok({error, _}) -> throw(interrupted);
out_ok(Result) -> Result.

out_recv(Socket, Size) ->
    {ok, Data} = out_ok(ssl:recv(Socket, Size)),
    Data.

%% Interim responses share one budget of header lines with the final one.
out_head(Socket, Lines) ->
    {http_response, {1, _}, Status, _} = out_recv(Socket, 0),
    {Headers, Left} = out_headers(Socket, Lines, []),
    case Status of
        101 -> throw(unexpected);
        _ when Status >= 100, Status < 200 -> out_head(Socket, Left);
        _ -> {Status, Headers}
    end.

out_headers(Socket, Lines, Seen) when Lines > 0 ->
    case out_recv(Socket, 0) of
        http_eoh -> {Seen, Lines - 1};
        {http_header, _, _, Name, Value} ->
            out_headers(Socket, Lines - 1, [{string:lowercase(Name), Value} | Seen])
    end.

%% Exactly one framing. Two answers about the length are not a valid response.
out_body(Socket, Headers, Max) ->
    Find = fun(Name) -> [Value || {Key, Value} <- Headers, Key =:= Name] end,
    case {Find(<<"transfer-encoding">>), Find(<<"content-length">>)} of
        {[], []} ->
            ok = ssl:setopts(Socket, [{packet, raw}]),
            out_rest(Socket, Max, <<>>);
        {[], [Digits]} ->
            match = re:run(Digits, <<"\\A[0-9]{1,15}\\z">>, [{capture, none}]),
            ok = ssl:setopts(Socket, [{packet, raw}]),
            out_take(Socket, out_fits(binary_to_integer(Digits), Max));
        {[Coding], []} ->
            <<"chunked">> = string:lowercase(Coding),
            out_chunks(Socket, Max, <<>>)
    end.

out_fits(Size, Max) when Size =< Max -> Size;
out_fits(_, _) -> throw(too_large).

out_take(_, 0) -> <<>>;
out_take(Socket, Size) -> out_recv(Socket, Size).

out_rest(Socket, Max, Seen) ->
    _ = out_fits(byte_size(Seen), Max),
    case ssl:recv(Socket, 0) of
        {ok, Bytes} -> out_rest(Socket, Max, <<Seen/binary, Bytes/binary>>);
        {error, closed} -> Seen;
        {error, _} -> throw(interrupted)
    end.

out_chunks(Socket, Max, Seen) ->
    ok = ssl:setopts(Socket, [{packet, line}]),
    {match, [Hex]} = re:run(out_recv(Socket, 0), <<"\\A([0-9A-Fa-f]{1,8})(?:;[^\\r\\n]*)?\\r\\n\\z">>,
                            [{capture, all_but_first, binary}]),
    case binary_to_integer(Hex, 16) of
        0 -> Seen;
        Size ->
            _ = out_fits(byte_size(Seen) + Size, Max),
            ok = ssl:setopts(Socket, [{packet, raw}]),
            <<Bytes:Size/binary, "\r\n">> = out_take(Socket, Size + 2),
            out_chunks(Socket, Max, <<Seen/binary, Bytes/binary>>)
    end.

out_json(Body) ->
    {Json, _, Rest} = json:decode(Body, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun(Key, Value, Acc) -> false = is_map_key(Key, Acc), Acc#{Key => Value} end,
        object_finish => fun(Object, Outer) -> {Object, Outer} end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    Json.

%% Only declared fields cross into Aiv. A text outside its declared set, a
%% wrong type or a missing field makes the whole response unexpected.
out_field(int, Value, Secret) when is_integer(Value) -> out_free(integer_to_binary(Value), Secret) orelse throw(unexpected), Value;
out_field(bool, Value, _) when is_boolean(Value) -> Value;
%% A reflected credential refuses the whole reply, so it is no error of an item.
out_field(string, Value, Secret) when is_binary(Value) -> out_free(Value, Secret) orelse throw(unexpected), Value;
%% The contract says that an item which does not fit is lost alone. The program
%% receives an error in its place.
out_field({item, Type}, Value, Secret) ->
    try {ok, out_field(Type, Value, Secret)} catch error:_ -> {error, nil} end;
out_field({set, Pairs}, Value, _) when is_binary(Value) -> {_, Tag} = lists:keyfind(Value, 1, Pairs), Tag;
out_field({list, Type}, Values, Secret) when is_list(Values) -> [out_field(Type, V, Secret) || V <- Values];
%% An object whose keys are data. JSON gives its entries no order, so the host
%% sorts them by key. Some providers write [] for an object without entries.
out_field({entries, _}, [], _) -> [];
out_field({entries, Type}, Object, Secret) when is_map(Object) ->
    [out_entry(Type, Entry, Secret) || Entry <- lists:sort(maps:to_list(Object))];
%% One text of the object says which fields it has. The program receives a text
%% that nobody listed only where the contract names a constructor for it.
out_field({choice, By, Cases, Other}, Object, Secret) when is_map(Object) ->
    {ok, Text} = out_at(By, Object),
    true = is_binary(Text),
    case lists:keyfind(Text, 1, Cases) of
        {_, Tag, []} -> Tag;
        {_, Tag, Fields} -> out_record(Tag, Fields, none, Object, Secret);
        false -> [Tag] = Other, {Tag, out_field(string, Text, Secret)}
    end;
out_field({record, Tag, Fields}, Object, Secret) when is_map(Object) ->
    out_record(Tag, Fields, none, Object, Secret).

out_entry({item, Type}, Entry, Secret) ->
    try {ok, out_entry(Type, Entry, Secret)} catch error:_ -> {error, nil} end;
out_entry({record, Tag, Fields}, {Key, Value}, Secret) ->
    %% Without this an entry that is null would be a record of absent fields.
    true = is_map(Value) orelse lists:keymember([], 1, Fields),
    out_record(Tag, Fields, Key, Value, Secret).

out_record(Tag, Fields, Name, Object, Secret) ->
    list_to_tuple([Tag | [case {out_place(Keys, Name, Object), Type} of
        {none, {optional, _}} -> {error, nil};
        {{ok, Value}, {optional, Inner}} -> {ok, out_field(Inner, Value, Secret)};
        {{ok, Value}, _} -> out_field(Type, Value, Secret)
    end || {Keys, Type} <- Fields]]).

out_place(key, Name, _) -> {ok, Name};
out_place(Keys, _, Object) -> out_at(Keys, Object).

%% JSON null and an absent key both mean that the provider sent no value.
out_at(_, null) -> none;
out_at([], Value) -> {ok, Value};
out_at([Key | Keys], Object) when is_map(Object) -> out_at(Keys, maps:get(Key, Object, null)).
