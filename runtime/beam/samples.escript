#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Run recorded provider replies through the generated host module. The Kit
%% writes the same aiv_outbound.erl that it packages. Each sample becomes the
%% bytes of a response and enters the host at out_answer, where a live reply
%% enters after the request was sent. samples_socket.erl stands in for the
%% connection. This script only says where a refused reply first differs from
%% the declaration.
main([]) ->
    code:del_path("."),
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    {ok, ssl, Socket} = compile:file("ssl.erl", [binary]),
    {module, ssl} = code:load_binary(ssl, "", Socket),
    {ok, Samples} = file:read_file("request.json"),
    {Results, Read} = lists:unzip([sample(M, Sample) || Sample <- json:decode(Samples)]),
    Answer = #{samples => Results, unseen => unseen(M, lists:append(Read))},
    ok = file:write_file("results.json", json:encode(Answer), [exclusive]).

sample(M, #{<<"call">> := Call, <<"status">> := Status, <<"headers">> := Headers,
            <<"body">> := Body, <<"request">> := Request}) ->
    #{max := Max, accept := Accept, refuse := Refuse} = Plan = M:plan(binary_to_list(Call)),
    put(recorded, {http_bin, iolist_to_binary(wire(Status, Headers, Body))}),
    Code = integer_to_binary(Status),
    Size = integer_to_binary(byte_size(Body)),
    Stated = announced(Headers),
    Result = M:out_answer(Plan, recorded, [], none),
    {Outcome, Why} = case Result of
        {answered, _, _} ->
            {<<"Answered">>, ["Status ", Code, " is accepted and the body matches the declared reply."]};
        {refused, _, _, _} ->
            {<<"Refused">>, ["Status ", Code, " is a declared refusal and the body matches the declared error."]};
        {unknown, {status, _}, _} ->
            {<<"Unknown(Status(", Code/binary, "))">>, ["Status ", Code, " is in neither accept nor refuse."]};
        {unknown, too_large, _} ->
            {<<"Unknown(TooLarge)">>,
             [case Stated of
                  none -> ["The body has ", Size];
                  _ -> ["content-length states ", Stated]
              end, " bytes and max_bytes is ", integer_to_binary(Max), "."]};
        {unknown, interrupted, _} ->
            {<<"Unknown(Interrupted)">>,
             text(cut(Stated, Size), <<"The reply ends before the host has read a whole response.">>)};
        {unknown, _, _} ->
            Read = case {lists:member(Status, Accept), lists:member(Status, Refuse)} of
                {true, _} -> body(M, maps:get(reply, Plan), Body);
                {_, true} -> body(M, maps:get(error, Plan), Body);
                _ -> none
            end,
            {<<"Unknown(Unexpected)">>,
             text(first([framing(Headers), cut(Stated, Size), Read]),
                  ["The host refuses the status line or the headers. The sample has ",
                   integer_to_binary(map_size(Headers)), " header lines."])}
    end,
    [To, _] = binary:split(Call, <<".">>),
    Shown = case Result of
        {answered, _, _} -> records(M, maps:get(reply, Plan), M:out_json(Body));
        {refused, _, _, _} -> records(M, maps:get(error, Plan), M:out_json(Body));
        _ -> []
    end,
    Fields = case Result of
        {answered, _, _} -> shown(M, maps:get(reply, Plan), Body);
        {refused, _, _, _} -> shown(M, maps:get(error, Plan), Body);
        _ -> shown(M, none, Body)
    end,
    {#{outcome => Outcome, why => iolist_to_binary(Why), request => request(M, Plan, Request),
       fields => Fields},
     [{{To, Tag}, Record} || {Tag, Record} <- Shown]}.

%% Every value of the body with its place, for the person who approves it.
%% The labels with a space cannot be a key, because such a key is quoted.
shown(M, Type, Body) ->
    try M:out_json(Body) of
        Json ->
            Read = maps:from_list(reads(M, Type, Json, [])),
            Leaves = leaves(Json, []),
            Seen = maps:from_list(Leaves),
            [value(Path, json:encode(Value),
                   case Read of
                       #{Path := absent} -> absent;
                       #{Path := read} -> read;
                       _ when Type =:= none -> read;
                       _ -> unread
                   end) || {Path, Value} <- Leaves]
            ++ [value(Path, "none", absent)
                || Path := absent <- maps:iterator(Read, ordered), not is_map_key(Path, Seen)]
    catch _:_ -> [#{path => <<"text body">>, value => iolist_to_binary(json:encode(Body)), mark => read}]
    end.

value(Path, Value, Mark) ->
    #{path => iolist_to_binary(place(Path)), value => iolist_to_binary(Value), mark => Mark}.

place([]) -> "JSON body";
place([Key | Path]) ->
    [part(Key) | [case Step of _ when is_integer(Step) -> part(Step); _ -> [".", part(Step)] end || Step <- Path]].

part(I) when is_integer(I) -> ["[", integer_to_binary(I), "]"];
part(Key) -> case word(Key) of true -> Key; false -> json:encode(Key) end.

leaves(Object, Path) when is_map(Object), map_size(Object) > 0 ->
    lists:append([leaves(Value, Path ++ [Key]) || Key := Value <- maps:iterator(Object, ordered)]);
leaves([_ | _] = Values, Path) ->
    lists:append([leaves(Value, Path ++ [I - 1]) || {I, Value} <- lists:enumerate(Values)]);
leaves(Value, Path) -> [{Path, Value}].

%% The places that the declaration reads, found with the decoder's out_at.
reads(M, {record, _, Fields}, Object, Path) ->
    lists:append([case M:out_at(Keys, Object) of
                      none -> [{Path ++ Keys, absent}];
                      {ok, Value} -> reads(M, Type, Value, Path ++ Keys)
                  end || {Keys, Type} <- Fields]);
reads(M, {optional, Type}, Value, Path) -> reads(M, Type, Value, Path);
reads(M, {list, Type}, [_ | _] = Values, Path) ->
    lists:append([reads(M, Type, Value, Path ++ [I - 1]) || {I, Value} <- lists:enumerate(Values)]);
reads(_, _, _, Path) -> [{Path, read}].

%% A key that a declaration can name. A recorded key can also be an address or
%% a line of a terminal, and naming that one in a refusal helps nobody.
word(Key) -> re:run(Key, <<"\\A[A-Za-z0-9_-]{1,64}\\z">>, [{capture, none}]) =:= match.

named(Keys) ->
    {Words, Others} = lists:partition(fun word/1, Keys),
    lists:join(", ", [quote(Key) || Key <- lists:sublist(Words, 8)]
               ++ [[integer_to_binary(length(Others)), " that a declaration cannot name"] || Others =/= []]).

%% Every declared record that the host read from an accepted reply, with the
%% object it came from. out_at finds each value, as it does for the host.
records(M, {record, Tag, Fields}, Object) ->
    [{Tag, {Fields, Object}}
     | lists:append([records(M, Type, Value) || {Keys, Type} <- Fields,
                                                {ok, Value} <- [M:out_at(Keys, Object)]])];
records(M, {optional, Type}, Value) -> records(M, Type, Value);
records(M, {list, Type}, Values) -> lists:append([records(M, Type, Value) || Value <- Values]);
records(_, _, _) -> [].

%% A field that no accepted reply fills passes every sample, whatever its path
%% says. So does the item type of a list that is always empty.
unseen(M, Read) ->
    Groups = maps:groups_from_list(fun({Key, _}) -> Key end, fun({_, Record}) -> Record end, Read),
    [#{destination => To, type => Tag, why => iolist_to_binary(Why)}
     || {To, Tag} := [{Fields, _} | _] = Records <- maps:iterator(Groups, ordered),
        {Keys, Type} <- Fields,
        Why <- claim(Groups, To, Keys, Type,
                     [Value || {_, Object} <- Records, {ok, Value} <- [M:out_at(Keys, Object)]],
                     [Object || {_, Object} <- Records], Fields)].

claim(_, _, Keys, _, [], Objects, Fields) ->
    Unread = lists:usort(lists:append([unread(Keys, Object, [K || {K, _} <- Fields]) || Object <- Objects])),
    [["No recorded reply has a value at ", name(Keys), ".",
      [[" Keys there that the declaration does not read: ",
        named(Unread), "."] || Unread =/= []],
      " Correct the path, record a reply that has it or remove the field."]];
claim(Groups, To, Keys, Type, Values, _, _) ->
    Item = item(Type),
    Known = case Item of {record, Inner, _} -> is_map_key({To, Inner}, Groups); _ -> false end,
    [["No recorded reply has an item in ", name(Keys),
      ". Record a reply that has one or remove the field."]
     || Item =/= none, not Known, lists:all(fun(Value) -> Value =:= [] end, Values)].

item({optional, Type}) -> item(Type);
item({list, Type}) -> Type;
item(_) -> none.

%% Keys beside the one that is missing, without those that another field reads.
unread([Key | Rest], Object, Fields) when is_map(Object) ->
    Here = [Keys || [First | Keys] <- Fields, First =:= Key, Keys =/= []],
    case Object of
        #{Key := Next} when Rest =/= [], is_map(Next) -> unread(Rest, Next, Here);
        _ -> maps:keys(Object) -- [First || [First | _] <- Fields]
    end;
unread(_, _, _) -> [].

%% The response as a provider sends it. A recording keeps a chunked body
%% without its chunk sizes, so it leaves as one chunk.
wire(Status, Headers, Body) ->
    Chunked = case Headers of
        #{<<"transfer-encoding">> := Coding} -> string:lowercase(Coding) =:= <<"chunked">>;
        _ -> false
    end,
    ["HTTP/1.1 ", integer_to_binary(Status), " Recorded\r\n",
     [[Name, ": ", Value, "\r\n"] || Name := Value <- maps:iterator(Headers, ordered)], "\r\n",
     case Chunked of
         true when Body =/= <<>> -> [integer_to_binary(byte_size(Body), 16), "\r\n", Body, "\r\n0\r\n\r\n"];
         true -> "0\r\n\r\n";
         false -> Body
     end].

%% The words below explain a verdict of the host. They never change one.
announced(#{<<"content-length">> := Digits} = Headers)
  when not is_map_key(<<"transfer-encoding">>, Headers) -> Digits;
announced(_) -> none.

cut(Stated, Size) when Stated =:= none; Stated =:= Size -> none;
cut(Stated, Size) -> ["content-length states ", Stated, " bytes and the body has ", Size, "."].

framing(#{<<"transfer-encoding">> := _, <<"content-length">> := _}) ->
    <<"The reply states both transfer-encoding and content-length. The host accepts one of them.">>;
framing(#{<<"transfer-encoding">> := Coding}) ->
    case string:lowercase(Coding) of
        <<"chunked">> -> none;
        _ -> <<"The host reads the transfer-encoding chunked and no other.">>
    end;
framing(_) -> none.

body(M, Type, Body) ->
    try M:out_json(Body) of
        Json -> place(M, Type, Json, [])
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
     " and the sample has ", case re:run(Value, <<"\\A[A-Za-z][A-Za-z0-9_.-]{0,63}\\z">>, [{capture, none}]) of
                                 match -> quote(Value);
                                 nomatch -> "a text that a closed set cannot hold"
                             end, "."];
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
            Others = lists:sort(maps:keys(Object)) -- [Key | Read],
            Label = case Read of [] -> " Other keys there: "; _ -> " Keys that the declaration does not read: " end,
            ["The declaration reads ", name(Path ++ Keys), " and the sample has no value there.",
             [[Label, named(Others), "."] || Others =/= []]]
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
%% what the sample states. The host adds headers of its own, so only the
%% stated headers are compared. A stated body is compared whole.
request(_, _, null) -> null;
request(M, #{body := {Encoding, Fields}} = Plan, #{<<"inputs">> := Inputs} = Stated) ->
    Sets = #{I => Pairs || {_, {set, Pairs}, I} <- Fields},
    Values = [case Sets of
                  #{I := Pairs} -> element(2, lists:keyfind(Value, 1, Pairs));
                  _ -> Value
              end || {I, Value} <- lists:enumerate(Inputs)],
    Difference = try iolist_to_binary(M:out_request(Plan, list_to_tuple(Values), none)) of
        Bytes -> differ(M, Encoding, Bytes, Stated)
    catch _:_ -> <<"The host refuses these inputs before it sends anything.">>
    end,
    case Difference of none -> null; _ -> iolist_to_binary(Difference) end.

differ(M, Encoding, Bytes, #{<<"method">> := Method, <<"path">> := Path, <<"headers">> := Headers,
                             <<"body">> := Body}) ->
    [Head, Sent] = binary:split(Bytes, <<"\r\n\r\n">>),
    [Line | Lines] = binary:split(Head, <<"\r\n">>, [global]),
    [SentMethod, SentPath, <<"HTTP/1.1">>] = binary:split(Line, <<" ">>, [global]),
    SentHeaders = maps:from_list([begin
        [Name, Value] = binary:split(Header, <<": ">>),
        {string:lowercase(Name), Value}
    end || Header <- Lines]),
    first([stated("Method", Method, SentMethod), stated("Path", Path, SentPath)]
          ++ [same(["Header ", Name], Value, maps:get(Name, SentHeaders, absent))
              || Name := Value <- maps:iterator(Headers, ordered)]
          ++ [whole(M, Encoding, Body, Sent)]).

%% A part that the sample leaves out is not compared.
stated(_, null, _) -> none;
stated(What, Value, Sent) -> same(What, Value, Sent).

%% A stated body is the whole body. Both are compared as values, key by key,
%% so a key with a dot is not a nested key and null is not an absent key.
whole(_, _, null, _) -> none;
whole(_, _, Body, Body) -> none;
whole(_, _, <<>>, _) -> <<"Body: the sample states none and the host sends one.">>;
whole(_, _, _, <<>>) -> <<"Body: the sample states one and the host sends none.">>;
whole(M, Encoding, Body, Sent) ->
    try decoded(M, Encoding, Body) of
        Stated -> values([], Stated, decoded(M, Encoding, Sent))
    catch _:_ -> ["The stated body is not in the declared encoding, ", atom_to_binary(Encoding), "."]
    end.

decoded(M, json, Body) -> M:out_json(Body);
%% A documented form often leaves brackets unescaped. Accept both spellings.
decoded(_, form, Body) ->
    Pairs = [case binary:split(Pair, <<"=">>) of
                 [Key, Value] -> {plain(Key), plain(Value)};
                 [Key] -> {plain(Key), <<>>}
             end || Pair <- binary:split(Body, <<"&">>, [global]), Pair =/= <<>>],
    maps:map(fun(_, [One]) -> One; (_, Many) -> Many end,
             maps:groups_from_list(fun({Key, _}) -> Key end, fun({_, Value}) -> Value end, Pairs)).

plain(Text) ->
    Plain = uri_string:percent_decode(binary:replace(Text, <<"+">>, <<" ">>, [global])),
    true = is_binary(Plain),
    Plain.

values(Path, Stated, Sent) when is_map(Stated), is_map(Sent) ->
    first([values(Path ++ [Key], maps:get(Key, Stated, absent), maps:get(Key, Sent, absent))
           || Key <- lists:usort(maps:keys(Stated) ++ maps:keys(Sent))]);
values([], Stated, Sent) -> same("Body", Stated, Sent);
values(Path, Stated, Sent) -> same(["Body field ", lists:join(".", Path)], Stated, Sent).

same(_, Value, Value) -> none;
same(What, absent, Sent) -> [What, ": the host sends ", show(Sent), " and the sample states nothing there."];
same(What, Value, absent) -> [What, ": the sample states ", show(Value), " and the host sends nothing there."];
same(What, Value, Sent) -> [What, ": the sample states ", show(Value), " and the host sends ", show(Sent), "."].

show(Value) -> json:encode(Value).
