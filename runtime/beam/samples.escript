#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Run recorded provider replies through the generated host module. The Kit
%% writes the same aiv_outbound.erl that it packages. Each sample becomes the
%% bytes of a response and enters the host at out_answer, where a live reply
%% enters after the request was sent. samples_socket.erl stands in for the
%% connection. This script only says where a refused reply first differs from
%% the declaration.
%%
%% It renders nothing. Its own words are strings, which are lists. Everything
%% that it reads from a sample, a declaration or the host is a binary. `say`
%% keeps the two apart, and show.rs turns a binary into something to read. A
%% literal written as a binary here comes out in quotes, which is the safe
%% mistake.
main([]) ->
    code:del_path("."),
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, export_all]),
    {module, M} = code:load_binary(M, "", Beam),
    {ok, ssl, Socket} = compile:file("ssl.erl", [binary]),
    {module, ssl} = code:load_binary(ssl, "", Socket),
    %% A report of a fault would print the reply that led to it.
    ok = logger:set_primary_config(level, none),
    %% The Kit holds the other end of this pipe and never writes. It closes when
    %% the Kit ends, however that happens, and then nobody waits for an answer.
    Kit = open_port({fd, 0, 0}, [in, eof]),
    {Pid, Ref} = bounded(fun() -> answer(M) end),
    receive
        {'DOWN', Ref, process, Pid, answered} -> ok;
        {'DOWN', Ref, process, Pid, {stopped, I, Why}} -> stopped(I, Why);
        {'DOWN', Ref, process, Pid, killed} -> stopped(null, memory);
        {'DOWN', Ref, process, Pid, Why} -> io:format(standard_error, "~0p~n", [fault(Why)]), halt(1);
        {Kit, eof} -> forget(), halt()
    after 120000 -> stopped(null, time)
    end.

%% Where the script itself failed. The reason can hold a text of the reply.
fault({_, [{M, F, A, At} | _]}) when is_integer(A) -> {M, F, A, proplists:get_value(line, At)};
fault(_) -> unknown.

%% The Kit reads this file first. The other one is then no result.
stopped(I, Why) -> ok = file:write_file("stopped.json", json:encode(#{stopped => I, why => Why})).

%% The Kit removes this folder, unless somebody killed it. The replies can hold
%% other people's data. The process that compares them still writes here, so a file
%% can appear between the last one deleted and the folder.
forget() ->
    {ok, Folder} = file:get_cwd(),
    gone(Folder, 100).

gone(_, 0) -> ok;
gone(Folder, Left) ->
    case file:del_dir_r(Folder) of
        ok -> ok;
        {error, enoent} -> ok;
        _ -> timer:sleep(10), gone(Folder, Left - 1)
    end.

%% The heap of one process. A file can hold any reply, also one that no program
%% would accept. This is enough to compare most of 1 MiB, the largest that a
%% declaration allows. The book has those that need more. The process that waits
%% for the others has the same limit, for what it keeps of all replies.
-define(MOST, 268435456).

bounded(Work) ->
    Heap = #{size => ?MOST div erlang:system_info(wordsize), kill => true, include_shared_binaries => true},
    spawn_opt(Work, [monitor, {max_heap_size, Heap}]).

%% The request has a line for each reply. The answer has one too, with a line for
%% each value after it. One reply is in memory at a time, in a process of its own,
%% so a refusal can name it.
answer(M) ->
    {ok, In} = file:open("request.json", [raw, binary, read, {read_ahead, 65536}]),
    {ok, First} = file:read_line(In),
    #{<<"list">> := List} = json:decode(First),
    Noted = replies(M, List, In, 0, 0, #{}),
    part(json:encode(#{unseen => unseen(Noted)})),
    exit(answered).

part(Text) -> ok = file:write_file("results.json", Text, [append]).

replies(M, List, In, I, Written, Noted) ->
    case file:read_line(In) of
        eof -> Noted;
        {ok, Line} ->
            {Size, New} = alone(I, fun() ->
                {Result, Rows, Notes} = sample(M, List, json:decode(Line)),
                All = Written + byte_size(Rows),
                All =< ?MOST div 2 orelse exit({stopped, I, listing}),
                part([json:encode(Result), Rows, $\n]),
                {All, Notes}
            end),
            replies(M, List, In, I + 1, Size, maps:merge_with(fun noted/3, Noted, New))
    end.

alone(I, Work) ->
    {Pid, Ref} = bounded(fun() -> exit({done, Work()}) end),
    receive
        {'DOWN', Ref, process, Pid, {done, Result}} -> Result;
        {'DOWN', Ref, process, Pid, killed} -> exit({stopped, I, memory});
        {'DOWN', Ref, process, Pid, Why} -> exit(Why)
    end.

sample(M, List, #{<<"call">> := Call, <<"status">> := Status, <<"headers">> := Headers,
                  <<"body">> := Body, <<"request">> := Request}) ->
    #{max := Max, accept := Accept, refuse := Refuse} = Plan = M:plan(binary_to_list(Call)),
    put(recorded, {http_bin, iolist_to_binary(wire(Status, Headers, Body))}),
    Code = integer_to_list(Status),
    Size = byte_size(Body),
    Stated = announced(Headers),
    Result = M:out_answer(Plan, recorded, [], none),
    {Outcome, Why} = case Result of
        {answered, _, _} ->
            {<<"Answered">>, ["Status ", Code, " is accepted and the body matches the declared reply."]};
        {refused, _, _, _} ->
            {<<"Refused">>, ["Status ", Code, " is a declared refusal and the body matches the declared error."]};
        {unknown, {status, _}, _} ->
            {iolist_to_binary(["Unknown(Status(", Code, "))"]), ["Status ", Code, " is in neither accept nor refuse."]};
        {unknown, too_large, _} ->
            {<<"Unknown(TooLarge)">>,
             [case Stated of
                  none -> ["The body has ", integer_to_list(Size), " bytes and max_bytes is "];
                  _ -> "content-length states more than max_bytes, which is "
              end, integer_to_list(Max), "."]};
        {unknown, interrupted, _} ->
            {<<"Unknown(Interrupted)">>,
             text(cut(Stated, Size), "The reply ends before the host has read a whole response.")};
        {unknown, _, _} ->
            Read = case {lists:member(Status, Accept), lists:member(Status, Refuse)} of
                {true, _} -> body(M, maps:get(reply, Plan), Body);
                {_, true} -> body(M, maps:get(error, Plan), Body);
                _ -> none
            end,
            {<<"Unknown(Unexpected)">>,
             text(first([framing(Headers), cut(Stated, Size), Read]),
                  ["The host refuses the status line or the headers. The sample has ",
                   integer_to_list(map_size(Headers)), " header lines."])}
    end,
    [To, _] = binary:split(Call, <<".">>),
    Notes = case Result of
        {answered, _, _} -> notes(M, To, maps:get(reply, Plan), M:out_json(Body), #{});
        {refused, _, _, _} -> notes(M, To, maps:get(error, Plan), M:out_json(Body), #{});
        _ -> #{}
    end,
    %% Only somebody who reads the replies gets every value of them.
    {Count, Rows} = case Result of
        _ when not List -> {0, <<>>};
        {answered, _, _} -> shown(M, maps:get(reply, Plan), Body);
        {refused, _, _, _} -> shown(M, maps:get(error, Plan), Body);
        _ -> shown(M, none, Body)
    end,
    {Difference, Built} = request(M, Plan, Request),
    {#{outcome => Outcome, why => say(Why), request => Difference, built => Built, rows => Count}, Rows, Notes}.

%% The words of this script as they are, and everything else marked.
say(Text) when is_binary(Text) -> [#{f => Text}];
say(#{p := _} = Place) -> [Place];
say([]) -> [];
say([Char | _] = Words) when is_integer(Char) -> [list_to_binary(Words)];
say(Parts) -> lists:append([say(Part) || Part <- Parts]).

%% Every value of the body with its place, for the person who approves it.
shown(M, Type, Body) ->
    try M:out_json(Body) of
        Json ->
            Read = maps:from_list(reads(M, Type, Json, [])),
            Absent = maps:filter(fun(_, How) -> How =:= absent end, Read),
            {Rows, Missing} = leaves(written(Body), [], {{0, <<>>}, Absent}, fun(Value, Path, {Before, Left}) ->
                Mark = case Read of
                    #{Path := How} -> How;
                    _ when Type =:= none; map_get(tl(Path), Read) =:= items -> read;
                    _ -> unread
                end,
                {row(Before, value(lists:reverse(Path), Value, Mark)), maps:remove(Path, Left)}
            end),
            lists:foldl(fun(Path, Before) -> row(Before, value(Path, none, absent)) end,
                        Rows, lists:sort([lists:reverse(Path) || Path <- maps:keys(Missing)]))
    catch _:_ -> row({0, <<>>}, value(none, Body, read))
    end.

%% One row after another, as the text that the Kit reads. A list of 500,000 of
%% them as terms needs more memory than the reply allows for itself.
row({Count, Before}, Row) -> {Count + 1, <<Before/binary, $\n, (iolist_to_binary(json:encode(Row)))/binary>>}.

%% A text, a number as the file wrote it, or a word of JSON.
value(Path, Text, Mark) when is_binary(Text) -> #{path => Path, text => Text, mark => Mark};
value(Path, {number, Digits}, Mark) -> #{path => Path, number => Digits, mark => Mark};
value(Path, Empty, Mark) when Empty =:= #{} -> #{path => Path, word => <<"{}">>, mark => Mark};
value(Path, [], Mark) -> #{path => Path, word => <<"[]">>, mark => Mark};
value(Path, Word, Mark) when is_atom(Word) -> #{path => Path, word => atom_to_binary(Word), mark => Mark}.

%% The host has read this body. Read it again without turning a number into
%% one that is only close to it.
written(Body) ->
    Digits = fun(Text) -> {number, Text} end,
    {Json, _, _} = json:decode(Body, ok, #{integer => Digits, float => Digits}),
    Json.

%% One leaf after another, none kept. A path goes from the inside out, so every
%% level shares the one above it. A copy for each level took 40 GB for 100,000
%% lists in a list.
leaves(Object, Path, Seen, Each) when is_map(Object), map_size(Object) > 0 ->
    maps:fold(fun(Key, Value, Found) -> leaves(Value, [Key | Path], Found, Each) end,
              Seen, maps:iterator(Object, ordered));
leaves([_ | _] = Values, Path, Seen, Each) ->
    {_, Last} = lists:foldl(fun(Value, {I, Found}) -> {I + 1, leaves(Value, [I | Path], Found, Each)} end,
                            {0, Seen}, Values),
    Last;
leaves(Value, Path, Seen, Each) -> Each(Value, Path, Seen).

%% The places that the declaration reads, found with the decoder's out_at, each
%% from the inside out too.
reads(M, {record, _, Fields}, Object, Path) ->
    lists:append([case M:out_at(Keys, Object) of
                      none -> [{lists:reverse(Keys, Path), absent}];
                      {ok, Value} -> reads(M, Type, Value, lists:reverse(Keys, Path))
                  end || {Keys, Type} <- Fields, Keys =/= key]);
reads(M, {optional, Type}, Value, Path) -> reads(M, Type, Value, Path);
reads(_, {list, Type}, [_ | _], Path) when is_atom(Type); element(1, Type) =:= set -> [{Path, items}];
reads(M, {list, Type}, [_ | _] = Values, Path) ->
    lists:append([reads(M, Type, Value, [I | Path]) || {I, Value} <- lists:enumerate(0, Values)]);
%% The key of an entry is data and stands in the place of its value.
reads(M, {entries, Type}, Object, Path) when is_map(Object) ->
    lists:append([reads(M, Type, Value, [Key | Path]) || Key := Value <- maps:iterator(Object, ordered)]);
reads(M, {item, Type}, Value, Path) ->
    %% The program gets nothing of an item that is lost.
    try reads(M, Type, Value, Path) catch _:_ -> [] end;
reads(M, {choice, By, Cases, _}, Object, Path) ->
    {ok, Text} = M:out_at(By, Object),
    [{lists:reverse(By, Path), read} | case lists:keyfind(Text, 1, Cases) of
        {_, _, Fields} -> reads(M, {record, none, Fields}, Object, Path);
        false -> []
    end];
reads(_, _, _, Path) -> [{Path, read}].

%% A key that a declaration can name. A recorded key can also be an address or
%% a line of a terminal, and naming that one in a refusal helps nobody.
word(Key) -> re:run(Key, <<"\\A[A-Za-z0-9_-]{1,64}\\z">>, [{capture, none}]) =:= match.

named(Keys) ->
    {Words, Others} = lists:partition(fun word/1, Keys),
    lists:join(", ", lists:sublist(Words, 8)
               ++ [[integer_to_list(length(Others)), " that a declaration cannot name"] || Others =/= []]).

%% What the declared records that the host read from an accepted reply say about
%% each of their fields: that it has a value, that this is an empty list, or which
%% keys stand there that no field reads. out_at finds each value, as it does for
%% the host. No record is kept, for a reply can have 350,000 of them.
notes(M, To, {record, Tag, Fields}, Object, Noted) ->
    Found = [{Keys, Type, M:out_at(Keys, Object)} || {Keys, Type} <- Fields],
    New = #{Keys => case Value of
                        {ok, []} -> empty;
                        {ok, _} -> filled;
                        %% A long key as decoded holds the whole reply.
                        none -> {none, #{binary:copy(Key) => []
                                         || Key <- unread(Keys, Object, [K || {K, _} <- Fields])}}
                    end || {Keys, _, Value} <- Found},
    lists:foldl(fun({_, Type, {ok, Value}}, Before) -> notes(M, To, Type, Value, Before);
                   (_, Before) -> Before
                end, maps:merge_with(fun noted/3, Noted, #{{To, Tag} => {Fields, New}}), Found);
notes(M, To, {optional, Type}, Value, Noted) -> notes(M, To, Type, Value, Noted);
notes(M, To, {list, Type}, Values, Noted) ->
    lists:foldl(fun(Value, Before) -> notes(M, To, Type, Value, Before) end, Noted, Values);
notes(_, _, _, _, Noted) -> Noted.

noted(_, {Fields, Old}, {_, New}) -> {Fields, maps:merge_with(fun(_, One, Two) -> both(One, Two) end, Old, New)}.

both(filled, _) -> filled;
both(_, filled) -> filled;
both(empty, _) -> empty;
both(_, empty) -> empty;
both({none, One}, {none, Two}) -> {none, maps:merge(One, Two)}.

%% A field that no accepted reply fills passes every sample, whatever its path
%% says. So does the item type of a list that is always empty.
unseen(Noted) ->
    [#{destination => To, type => Tag, why => say(Why)}
     || {To, Tag} := {Fields, Notes} <- maps:iterator(Noted, ordered),
        {Keys, Type} <- Fields,
        Why <- claim(Noted, To, Keys, Type, maps:get(Keys, Notes))].

claim(_, _, Keys, _, {none, Found}) ->
    Unread = lists:sort(maps:keys(Found)),
    [["No recorded reply has a value at ", name(Keys), ".",
      [[" Keys there that the declaration does not read: ",
        named(Unread), "."] || Unread =/= []],
      " Correct the path, record a reply that has it or remove the field."]];
claim(Noted, To, Keys, Type, Note) ->
    Item = item(Type),
    Known = case Item of {record, Inner, _} -> is_map_key({To, Inner}, Noted); _ -> false end,
    [["No recorded reply has an item in ", name(Keys),
      ". Record a reply that has one or remove the field."]
     || Item =/= none, not Known, Note =:= empty].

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

cut(none, _) -> none;
cut(Stated, Size) ->
    case integer_to_binary(Size) of
        Stated -> none;
        _ -> ["content-length does not match the body, which has ", integer_to_list(Size), " bytes."]
    end.

framing(#{<<"transfer-encoding">> := _, <<"content-length">> := _}) ->
    "The reply states both transfer-encoding and content-length. The host accepts one of them.";
framing(#{<<"transfer-encoding">> := Coding}) ->
    case string:lowercase(Coding) of
        <<"chunked">> -> none;
        _ -> "The host reads the transfer-encoding chunked and no other."
    end;
framing(_) -> none.

body(M, Type, Body) ->
    try M:out_json(Body) of
        Json -> place(M, Type, Json, [])
    catch _:_ -> "The body is not one JSON value with distinct keys."
    end.

text(none, Default) -> Default;
text(Found, _) -> Found.

first(Found) -> until(fun(Text) -> Text end, Found).

%% The first text. The next 350,000 can be wrong too, and nobody reads those.
until(_, []) -> none;
until(Look, [One | Rest]) ->
    case Look(One) of
        none -> until(Look, Rest);
        Text -> Text
    end.

%% Narrow a refusal to the first declared place. Each verdict is out_field's
%% or out_at's own, so this names a place and can never change an outcome.
place(M, Type, Value, Path) ->
    try M:out_field(Type, Value, none) of
        _ -> none
    catch _:_ -> inside(M, Type, Value, Path)
    end.

inside(M, {record, _, Fields}, Object, Path) when is_map(Object) ->
    Read = [Key || {[Key | _], _} <- Fields],
    until(fun({Keys, Type}) -> field(M, Keys, Type, Object, Path, Read) end, Fields);
%% An entry has a number and not its key, which is data.
inside(M, {entries, {record, _, Fields}}, Object, Path) when is_map(Object) ->
    Own = [Field || {Keys, _} = Field <- Fields, Keys =/= key],
    until(fun({I, {_, Value}}) ->
              until(fun({Keys, Type}) -> field(M, Keys, Type, Value, Path ++ [I], []) end, Own)
          end, lists:enumerate(0, lists:sort(maps:to_list(Object))));
inside(M, {choice, By, Cases, Other}, Object, Path) when is_map(Object) ->
    Text = try M:out_at(By, Object) of {ok, Found} -> Found; none -> null catch _:_ -> null end,
    case lists:keyfind(Text, 1, Cases) of
        {_, _, Fields} -> inside(M, {record, none, Fields}, Object, Path);
        false when is_binary(Text), Other =:= [] ->
            [name(Path ++ By), " chooses one of ", lists:join(", ", [Wire || {Wire, _, _} <- Cases]),
             " and the sample has ", string:slice(Text, 0, 64), "."];
        false when is_binary(Text) -> none;
        false -> [name(Path ++ By), " chooses the form of the object and the sample has no text there."]
    end;
inside(M, {list, Type}, Values, Path) when is_list(Values) ->
    until(fun({I, Value}) -> place(M, Type, Value, Path ++ [I]) end, lists:enumerate(0, Values));
inside(_, {set, Pairs}, Text, Path) when is_binary(Text) ->
    [name(Path), " is declared one of ", lists:join(", ", [Wire || {Wire, _} <- Pairs]),
     " and the sample has another text."];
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
name(Path) -> #{p => Path}.

declared(string) -> "String";
declared(int) -> "Int";
declared(bool) -> "Bool";
declared({set, _}) -> "a text of a closed set";
declared({list, _}) -> "a list";
declared({entries, _}) -> "an object whose keys are data";
declared({choice, _, _, _}) -> "an object with one of several forms";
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
%% stated headers are compared. A stated body is compared whole. The first
%% result names the part that differs and never a value. The second holds what
%% the host sends for each stated part, for the person who reads both.
request(_, _, null) -> {null, null};
request(M, #{body := {Encoding, Fields}} = Plan, #{<<"inputs">> := Inputs} = Stated) ->
    Sets = #{I => Pairs || {_, {set, Pairs}, I} <- Fields},
    Values = [case Sets of
                  #{I := Pairs} -> element(2, lists:keyfind(Value, 1, Pairs));
                  _ -> Value
              end || {I, Value} <- lists:enumerate(Inputs)],
    try iolist_to_binary(M:out_request(Plan, list_to_tuple(Values), none)) of
        Bytes ->
            Built = built(Bytes),
            {case differ(M, Encoding, Built, Stated) of none -> null; Difference -> say(Difference) end, Built}
    catch _:_ -> {say("The host refuses these inputs before it sends anything."), null}
    end.

built(Bytes) ->
    [Head, Body] = binary:split(Bytes, <<"\r\n\r\n">>),
    [Line | Lines] = binary:split(Head, <<"\r\n">>, [global]),
    [Method, Path, <<"HTTP/1.1">>] = binary:split(Line, <<" ">>, [global]),
    Headers = maps:from_list([begin
        [Name, Value] = binary:split(Header, <<": ">>),
        {string:lowercase(Name), Value}
    end || Header <- Lines]),
    #{method => Method, path => Path, headers => Headers, body => Body}.

differ(M, Encoding, #{method := SentMethod, path := SentPath, headers := SentHeaders, body := Sent},
       #{<<"method">> := Method, <<"path">> := Path, <<"headers">> := Headers, <<"body">> := Body}) ->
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
whole(_, _, <<>>, _) -> same("Body", absent, sent);
whole(_, _, _, <<>>) -> same("Body", stated, absent);
whole(M, Encoding, Body, Sent) ->
    try decoded(M, Encoding, Body) of
        Stated -> values(Encoding, [], Stated, decoded(M, Encoding, Sent))
    catch _:_ -> ["The stated body is not in the declared encoding, ", atom_to_list(Encoding), "."]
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

values(Encoding, Path, Stated, Sent) when is_map(Stated), is_map(Sent) ->
    first([values(Encoding, Path ++ [Key], maps:get(Key, Stated, absent), maps:get(Key, Sent, absent))
           || Key <- lists:usort(maps:keys(Stated) ++ maps:keys(Sent))]);
values(_, [], Stated, Sent) -> same("Body", Stated, Sent);
%% The host writes metadata.order as metadata[order] in a form.
values(form, [Key], Stated, Sent) ->
    Path = case re:run(Key, <<"\\A[\\w-]+(\\[[\\w-]+\\])+\\z">>, [{capture, none}]) of
        match -> binary:split(Key, [<<"[">>, <<"][">>, <<"]">>], [global, trim]);
        nomatch -> [Key]
    end,
    same(["Body field ", name(Path)], Stated, Sent);
values(_, Path, Stated, Sent) -> same(["Body field ", name(Path)], Stated, Sent).

same(_, Value, Value) -> none;
same(What, absent, _) -> [What, ": the host sends it and the sample states nothing there."];
same(What, _, absent) -> [What, ": the sample states it and the host sends nothing there."];
same(What, _, _) -> [What, ": the sample and the host differ."].
