#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Run recorded provider replies through the generated host module. The Kit
%% writes the same aiv_outbound.erl that it packages. Every outcome and every
%% request below comes from that module's own functions. This script only
%% says where a refused body first differs from the declaration.
main([]) ->
    code:del_path("."),
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    {ok, Samples} = file:read_file("request.json"),
    Results = [sample(M, Sample) || Sample <- json:decode(Samples)],
    ok = file:write_file("results.json", json:encode(Results), [exclusive]).

sample(M, #{<<"call">> := Call, <<"status">> := Status, <<"headers">> := Headers,
            <<"body">> := Body, <<"request">> := Request}) ->
    #{max := Max, accept := Accept} = Plan = M:plan(binary_to_list(Call)),
    %% The size rule of a reply with a content length.
    Read = fun() -> _ = M:out_fits(byte_size(Body), Max), Body end,
    Code = integer_to_binary(Status),
    {Outcome, Why} = case M:out_decide(Plan, Status, maps:to_list(Headers), Read, none) of
        {answered, _, _} ->
            {<<"Answered">>, ["Status ", Code, " is accepted and the body matches the declared reply."]};
        {refused, _, _, _} ->
            {<<"Refused">>, ["Status ", Code, " is a declared refusal and the body matches the declared error."]};
        {unknown, {status, _}, _} ->
            {<<"Unknown(Status(", Code/binary, "))">>, ["Status ", Code, " is in neither accept nor refuse."]};
        {unknown, too_large, _} ->
            {<<"Unknown(TooLarge)">>, ["The body has ", integer_to_binary(byte_size(Body)),
                                       " bytes and max_bytes is ", integer_to_binary(Max), "."]};
        {unknown, _, _} ->
            Type = maps:get(case lists:member(Status, Accept) of true -> reply; false -> error end, Plan),
            {<<"Unknown(Unexpected)">>, body(M, Type, Body)}
    end,
    #{outcome => Outcome, why => iolist_to_binary(Why), request => request(M, Plan, Request)}.

body(M, Type, Body) ->
    try M:out_json(Body) of
        Json -> text(place(M, Type, Json, []), <<"The host refuses the body.">>)
    catch _:_ -> <<"The body is not one JSON value with distinct keys.">>
    end.

text(none, Default) -> Default;
text(Found, _) -> Found.

first(Found) -> hd([Text || Text <- Found, Text =/= none] ++ [none]).

%% Narrow a refusal to the first declared place. Each verdict is out_field's
%% or out_at's own, so this names a place and can never change an outcome.
place(M, Type, Value, Path) ->
    try M:out_field(Type, Value, none) of
        _ -> none
    catch _:_ -> inside(M, Type, Value, Path)
    end.

inside(M, {record, _, Fields}, Object, Path) when is_map(Object) ->
    Read = [Key || {[Key | _], _} <- Fields],
    first([field(M, Keys, Type, Object, Path, Read) || {Keys, Type} <- Fields]);
inside(M, {list, Type}, Values, Path) when is_list(Values) ->
    first([place(M, Type, Value, Path ++ [["[", integer_to_binary(I - 1), "]"]])
           || {I, Value} <- lists:enumerate(Values)]);
inside(_, {set, Pairs}, Value, Path) when is_binary(Value) ->
    [name(Path), " is declared one of ", lists:join(", ", [Wire || {Wire, _} <- Pairs]),
     " and the sample has ", quote(string:slice(Value, 0, 64)), "."];
inside(_, Type, Value, Path) ->
    [name(Path), " is declared ", declared(Type), " and the sample has ", found(Value), "."].

field(M, Keys, Type, Object, Path, Read) ->
    try {M:out_at(Keys, Object), Type} of
        {none, {optional, _}} -> none;
        {none, _} -> absent(Keys, Object, Path, Keys, Read);
        {{ok, Value}, {optional, Inner}} -> place(M, Inner, Value, Path ++ Keys);
        {{ok, Value}, _} -> place(M, Type, Value, Path ++ Keys)
    catch _:_ -> absent(Keys, Object, Path, Keys, Read)
    end.

%% Follow the keys as far as the sample goes and describe that level.
absent([Key | Rest], Object, Path, Keys, Read) when is_map(Object) ->
    case Object of
        #{Key := Next} when Rest =/= [], Next =/= null ->
            absent(Rest, Next, Path ++ [Key], Rest, []);
        _ ->
            Others = lists:sublist(lists:sort(maps:keys(Object)) -- [Key | Read], 8),
            Label = case Read of [] -> " Other keys there: "; _ -> " Keys that the declaration does not read: " end,
            ["The declaration reads ", name(Path ++ Keys), " and the sample has no value there.",
             [[Label, lists:join(", ", [quote(K) || K <- Others]), "."] || Others =/= []]]
    end;
absent(_, Value, Path, Keys, _) ->
    ["The declaration reads ", name(Path ++ Keys), " and ", name(Path), " holds ", found(Value), "."].

name([]) -> "The body";
name(Path) -> quote(lists:foldl(fun(["[" | _] = Index, Seen) -> [Seen, Index];
                                   (Key, []) -> Key;
                                   (Key, Seen) -> [Seen, ".", Key]
                                end, [], Path)).

quote(Text) -> ["\"", Text, "\""].

declared(string) -> "String";
declared(int) -> "Int";
declared(bool) -> "Bool";
declared({set, _}) -> "a text of a closed set";
declared({list, _}) -> "a list";
declared({record, _, _}) -> "an object".

%% Only the kind of a value. A recorded text may be personal data.
found(Value) when is_binary(Value) -> "a text";
found(Value) when is_integer(Value) -> "an integer";
found(Value) when is_float(Value) -> "a number with a fraction";
found(Value) when is_boolean(Value) -> "a boolean";
found(Value) when is_list(Value) -> "a list";
found(Value) when is_map(Value) -> "an object";
found(null) -> "null".

%% The request that out_request builds from the stated inputs, compared with
%% what the sample states. The host may send more than the sample shows.
request(_, _, null) -> null;
request(M, #{body := {Encoding, Fields}} = Plan, #{<<"inputs">> := Inputs} = Stated) ->
    Sets = #{I => Pairs || {_, {set, Pairs}, I} <- Fields},
    Values = [case Sets of
                  #{I := Pairs} -> element(2, lists:keyfind(Value, 1, Pairs));
                  _ -> Value
              end || {I, Value} <- lists:enumerate(Inputs)],
    Difference = try iolist_to_binary(M:out_request(Plan, list_to_tuple(Values), none)) of
        Bytes -> differ(Encoding, Bytes, Stated)
    catch _:_ -> <<"The host refuses these inputs before it sends anything.">>
    end,
    case Difference of none -> null; _ -> iolist_to_binary(Difference) end.

differ(Encoding, Bytes, #{<<"method">> := Method, <<"path">> := Path, <<"headers">> := Headers,
                          <<"body">> := Body}) ->
    [Head, Sent] = binary:split(Bytes, <<"\r\n\r\n">>),
    [Line | Lines] = binary:split(Head, <<"\r\n">>, [global]),
    [SentMethod, SentPath, <<"HTTP/1.1">>] = binary:split(Line, <<" ">>, [global]),
    SentHeaders = maps:from_list([begin
        [Name, Value] = binary:split(Header, <<": ">>),
        {string:lowercase(Name), Value}
    end || Header <- Lines]),
    first([same("Method", Method, SentMethod), same("Path", Path, SentPath)]
          ++ [same(["Header ", Name], Value, maps:get(Name, SentHeaders, null))
              || Name := Value <- maps:iterator(Headers, ordered)]
          ++ fields(Encoding, Body, Sent)).

fields(_, null, _) -> [];
fields(Encoding, Body, Sent) ->
    try {pairs(Encoding, Body), pairs(Encoding, Sent)} of
        {Stated, Built} ->
            [same(["Body field ", Key], Value, proplists:get_value(Key, Built, null))
             || {Key, Value} <- Stated]
    catch _:_ -> [["The stated body is not in the declared encoding, ", atom_to_binary(Encoding), "."]]
    end.

pairs(_, <<>>) -> [];
pairs(json, Body) -> flat([], json:decode(Body));
%% A documented form often leaves brackets unescaped. Accept both spellings.
pairs(form, Body) ->
    [case binary:split(Pair, <<"=">>) of
         [Key, Value] -> {plain(Key), plain(Value)};
         [Key] -> {plain(Key), <<>>}
     end || Pair <- binary:split(Body, <<"&">>, [global]), Pair =/= <<>>].

plain(Text) ->
    Plain = uri_string:percent_decode(binary:replace(Text, <<"+">>, <<" ">>, [global])),
    true = is_binary(Plain),
    Plain.

flat(Path, Object) when is_map(Object), map_size(Object) > 0 ->
    lists:append([flat(Path ++ [Key], Value) || Key := Value <- maps:iterator(Object, ordered)]);
flat(Path, Value) -> [{iolist_to_binary(lists:join(".", Path)), Value}].

same(_, null, _) -> none;
same(_, Value, Value) -> none;
same(What, Value, null) -> [What, ": the sample states ", show(Value), " and the host sends nothing there."];
same(What, Value, Sent) -> [What, ": the sample states ", show(Value), " and the host sends ", show(Sent), "."].

show(Value) -> json:encode(Value).
