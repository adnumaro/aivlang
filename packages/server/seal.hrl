%% How the service seals what it stores. Only the trusted host sees key material.
%%
%%   sealed    nonce 24, text, tag 16. XAES-256-GCM (https://c2sp.org/XAES-256-GCM)
%%   row       number of the key 1, sealed
%%   version   number of the key 1, size of the head 3, head, parts. All of these are sealed
%%   part      salt 16, fields
%%
%% No key has the number 0. So a value that begins with 0 is free for another form.
%%
%% The head of a version says who wrote it and when, how many changes each sort of reader could see
%% (`seen`, gate.hrl), and for each part its size, its holders and the names of its fields. No field
%% of the program is in it, so a list opens the head alone. The fields stand in the parts. One
%% without holders is about nobody, and the key of the service opens it. One with a holder is about
%% that person, and only their key opens it. Every version has a part for each of them, and only a
%% service with its people in the database has any but the first sort. The parts stand in the order
%% of their holders, no two have the same, and no field stands twice.
%% A list of two holders is free for a datum about two people, and refused so far.
%%
%% `asked` in a head says what the request held, so that a repeated one is known. It is
%% HMAC-SHA-256 of seal_bound(seal_form(Request)), and the key is the salts of all parts in their
%% order, one after the other. So only whoever opens every part can test a guess, and once the
%% fields of one part are destroyed nobody can. If a version does not store all that its request
%% said, whoever sent it and everybody whom the record is about, before the change or after it, has
%% a part there, also without a field.
%%
%% A program refuses what it does not know: a use in a row of `keys`, a name in a head, and anything
%% more about a part. A later one can mean something by it that changes the rest.
%%
%% A text is rounded up before it is sealed, so its size says little.
%%
%% The functions here hold keys, and a failure shows the arguments of a function in its trace. So
%% whatever does not open ends with `error`, or with an exception that carries nothing.

%% One sealed version. It has room for a command of 1 MiB, rounded up, and for more than one part.
%% The table and the client of PostgreSQL have the same limit.
-define(MAX_SEALED, 1310720).

%% What a stored command has to be. The host that keeps grants looks for more.
-ifdef(AIV_GATED).
-define(STORED(Command), gate_stored(Command)).
-else.
-define(STORED(Command), stored(Command)).
-endif.

%% ---- the keys ----

%% A namespace has random keys. They lie in its table `keys`, wrapped with the root key of the
%% operator, and a change of the root wraps that row again and nothing else. Only a start of the
%% service reads the row, and the service never writes it. If the people are in the database, each
%% of them has a row too, and one of the keys of the service seals those.
%%
%%   keys      holder 17, mark 8, row
%%   text      for each key what it is for 1, its number 1, its size 2, the key
%%
%% A record that stands for a person without an account has such a row as well.
%%
%% The mark says which root wraps the row, so no root is ever tried. It follows from the root and
%% tells nothing about it. A person has none.
%%
%% Every row begins with the number of the key for the rows of people. It seals theirs, and the one
%% of the service has it inside. So PostgreSQL sees whether both still belong together.

%% Whose keys a row has: a byte for the sort of holder and 16 that say which one.
seal_service() -> <<1, 0:128>>.
seal_person(Person) -> <<2, Person:16/binary>>.
%% A record that stands for somebody, by a random number of its own.
seal_standing() -> <<3, (crypto:strong_rand_bytes(16))/binary>>.

%% What a key is for. The third one makes the reference to a person, and it never changes: not with
%% another root, not after a leak. With another one the author of an old record would be nobody
%% any more, and could count as their own reviewer. Only the row of a person or of a record that
%% stands for one has the fourth one, which says who it is. Only the service has the fifth one. It
%% seals the rows of people in `keys` and nothing else, so a process of its own can have it some day,
%% and the one with the pages need not.
%%
%% The last two are no keys. They say what became of a person or of a record that stands for one, with
%% the number 1, and a row has one of them at most:
%%
%%   ERASED    a state 1, the day on which it was 8, and for a person 16 random bytes. The state is 1 as
%%             long as parts of theirs can be left in the versions, and then 2. No key is left in the
%%             row and no name. A record keeps the SHA-256 of its name, because others name it
%%   ENDS      whoever has the row is closed: from which moment on they can be erased 8, and for a
%%             person 16 random bytes. Everything else is there as before, so until then it can be undone
%%
%% Each of the two times is an unsigned number of seconds since 1970 in UTC, in network order, by the
%% clock of PostgreSQL. A day is its first second.
%%
%% The table does not say who is closed or erased. So the digest of such a person in its column `name` is
%% HMAC-SHA-256 with the second key of seal_bound(["nobody", the 16 random bytes]), and each step of an
%% erasure takes new ones.
%%
%% A row with any other use, or with one of these two in another form, is closed for this program. The
%% uses from 128 on are free for what a program that does not know them may pass over.
-define(SEALS, 1).
-define(FINDS, 2).
-define(REFERS, 3).
-define(NAMES, 4).
-define(WRAPS, 5).
-define(ERASED, 6).
-define(ENDS, 7).

%% Every row of `keys` has this size before it is sealed, so none tells how long a name is, or who is
%% closed or erased. The longest name has 128 letters. Whoever has it and is closed leaves 36 bytes, which
%% is what a second key needs.
-define(KEPT_TEXT, 256).

%% ---- the root key ----

-include_lib("kernel/include/file.hrl").

%% The root key of the operator comes from a file, whose absolute path is in AIV_KEY_FILE. A key in a
%% variable stands in `ps` for every program of the same account, also after this one has taken the
%% variable away.
%%
%%   line      name of the namespace, space, 64 hexadecimal digits in lower case
%%
%% The name is there so that nobody gives a namespace the root of another one, above all not
%% `aivk deploy`, which would make a new one with it. The first line of a namespace is its root. A
%% second one is the root from before a change, and only `aivk migrate` opens anything with it. If a
%% service took both, somebody could put back the tables from before a leak, and it would start.
%% `aivk repartition` gets a line for each of its two namespaces.
%%
%% Anything else is refused, so a later program can mean something by it. A directory of files has no
%% name that an operator gave it, so it takes the first line of any file.
seal_root(Ns) -> hd(seal_roots(Ns)).

seal_roots(Ns) ->
    %% Startup and migration run in one process. A change of file between
    %% primaries or between unwrapping and wrapping must not change its keys.
    Lines = [{Other, _} | _] = case get(aiv_root_lines) of
        undefined ->
            ok = seal_known(),
            Read = seal_lines(Ns),
            put(aiv_root_lines, Read),
            Read;
        Read -> Read
    end,
    case [Root || {Name, Root} <- Lines, Ns =:= any orelse Name =:= Ns] of
        [] -> seal_unusable(["It is for the namespace ", Other, " and not for ", Ns, ". Each namespace has a file of its own."]);
        [<<Byte, _/binary>> = Root | _] = Roots ->
            %% The one from before can be like that, or nobody could leave it.
            Root =:= binary:copy(<<Byte>>, 32) andalso
                seal_unusable("Its root key is one byte again and again, so anybody can guess it. aivk key new FILE --postgres NAMESPACE makes a random one."),
            Roots
    end.

%% The one place that reads the file. A line feed at the end can be missing, because a store of
%% secrets often gives a value without one. Two files that are glued together that way make a line
%% that is none.
seal_lines(Ns) ->
    Path = os:getenv("AIV_KEY_FILE", ""),
    Whose = case Ns of any -> ""; _ -> [" of the namespace ", Ns] end,
    absolute =:= filename:pathtype(Path) orelse
        seal_stops(["Set AIV_KEY_FILE to the absolute path of the file with the root key", Whose, ". aivk key new FILE --postgres NAMESPACE makes one for a new namespace."]),
    %% Opening a pipe would wait for a writer. Check the file itself once it is open.
    seal_read(case filelib:is_regular(Path) andalso file:open(Path, [read, raw, binary]) of
        {ok, File} -> try seal_file(File) after file:close(File) end;
        _ -> none
    end).

seal_file(File) ->
    case file:read_file_info(File, [{time, posix}]) of
        {ok, #file_info{type = regular, uid = Uid, mode = Mode}} when is_integer(Uid), is_integer(Mode) ->
            case seal_key_mode(Uid, Mode) of
                true -> file:read(File, 512);
                false -> exposed
            end;
        _ -> none
    end.

%% A service manager can give one group read access to a file owned by root.
seal_key_mode(0, Mode) -> Mode band 8#037 =:= 0;
seal_key_mode(_, Mode) -> Mode band 8#077 =:= 0.

seal_read(exposed) ->
    seal_unusable(["Other accounts of this computer can reach it. Let only the account of the service read it: chmod 600 ",
                   os:getenv("AIV_KEY_FILE"), ". In a container give the secret the mode 0400 or 0440."]);
seal_read(eof) -> seal_unusable("It is empty.");
seal_read({ok, <<16#EF, 16#BB, 16#BF, _/binary>>}) ->
    seal_unusable("It begins with a byte order mark, which some editors write. Save it without one.");
seal_read({ok, Text}) ->
    nomatch =:= binary:match(Text, <<"\r">>) orelse
        seal_unusable("It has a carriage return, as files of Windows do. Save it with the line ends of Unix."),
    Lines = binary:split(re:replace(Text, "\n\\z", "", [{return, binary}]), <<"\n">>, [global]),
    lists:member(<<>>, Lines) andalso seal_unusable("It has an empty line. Take it out."),
    length(Lines) > 2 andalso
        seal_unusable("It has more than two lines. The first one has the root key, and only a change of it needs a second one, with the key from before."),
    Roots = [case re:run(Line, "\\A([a-z][a-z0-9_]{0,40}) ([0-9a-f]{64})\\z", [{capture, all_but_first, binary}]) of
        {match, [Name, Hex]} -> {Name, binary:decode_hex(Hex)};
        nomatch -> seal_unusable(["Line ", integer_to_list(N), " is not the name of the namespace, a space and 64 hexadecimal digits in lower case."])
    end || {N, Line} <- lists:enumerate(Lines)],
    length(lists:uniq([Root || {_, Root} <- Roots])) =:= length(Roots) orelse
        seal_unusable("Both lines have the same key. The first one is for the new key and the second one for the key from before."),
    Roots;
seal_read(_) -> seal_unusable("This account cannot read a file there.").

seal_unusable(Why) -> seal_stops(["AIV_KEY_FILE names ", os:getenv("AIV_KEY_FILE", ""), ". ", Why]).

%% Without the root nothing goes on. Whoever started this program reads one line about it, which has
%% nothing of the file but the name of a namespace. The Kit knows the status and shows that line.
seal_stops(Why) ->
    io:format(standard_error, "~ts~n", [Why]),
    halt(79).

%% Nobody needs the root after the keys are open. A service says that its file has a second line,
%% because no command looks at that file.
seal_forget() ->
    case erase(aiv_root_lines) of
        [_, _] ->
            io:format(standard_error, "The file that AIV_KEY_FILE names has a second line. Only aivk migrate and aivk repartition read it. Take it out when they are done, and keep the old key apart from the backups.~n", []);
        _ -> ok
    end,
    true = os:unsetenv("AIV_KEY_FILE"),
    ok.

%% Where values belong: a namespace, one of its primaries or a directory of files.
seal_scope(Place) -> seal_bound(Place).

%% New keys, for a new namespace or after a leak. A value says by its number, from 1 to 255, which
%% one seals it. No value keeps an old one, so the numbers can begin again. All of them have the
%% same number.
seal_new() -> seal_renew([{?SEALS, 0, <<>>}, {?REFERS, 1, crypto:strong_rand_bytes(32)}]).
seal_renew(Keys) ->
    [Last] = [Number || {?SEALS, Number, _} <- Keys],
    [{Use, Last rem 255 + 1, crypto:strong_rand_bytes(32)} || Use <- [?SEALS, ?FINDS, ?WRAPS]] ++ [Own || {?REFERS, _, _} = Own <- Keys].

%% What the row of a person holds. The person is 16 random bytes, their number, which every table
%% has in clear, and this row is the one place with their name.
%%
%%   SEALS     its number is that of the keys of the service, 32 random bytes. It seals what is
%%             about them
%%   REFERS    number 1, 16 random bytes that never change. The reference to them in a record, the
%%             ids of their requests and the keys of their new records come from these. Nothing
%%             comes from their number, because everybody who reads a table has it
%%   NAMES     number 1, the name
seal_somebody(#{number := Number}, Name) ->
    [{?SEALS, Number, crypto:strong_rand_bytes(32)}, {?REFERS, 1, crypto:strong_rand_bytes(16)}, {?NAMES, 1, Name}].

%% The person of a row, or `closed` if it does not say who that is.
seal_who(Keys) ->
    case #{Use => Key || {Use, _, Key} <- Keys} of
        #{?REFERS := Refers, ?NAMES := Name} -> #{refers => Refers, name => Name};
        _ -> closed
    end.

%% The same for a record that stands for a person. It refers to nobody, and NAMES has the SHA-256 of
%% its whole name, because that can be longer than a row.
seal_stands(#{number := Number}, <<Whole:32/binary>>) ->
    [{?SEALS, Number, crypto:strong_rand_bytes(32)}, {?NAMES, 1, Whole}].

%% Who a row says that it belongs to: the name of a person or the SHA-256 of a record. Whoever is
%% erased can have none.
seal_says(Keys) -> case lists:keyfind(?NAMES, 1, Keys) of {_, _, Name} -> Name; false -> none end.

%% What opens the parts of a holder: their key, {ends, Key} if they are closed, or `erased`.
seal_opens(Keys) ->
    case seal_state(Keys) of
        {erased, _, _} -> erased;
        At ->
            {?SEALS, Number, Key} = lists:keyfind(?SEALS, 1, Keys),
            Own = {Number, seal_key(Key)},
            case At of open -> Own; {ends, _} -> {ends, Own} end
    end.

%% For whoever seals a version again. What it has about somebody who is closed stays theirs, so their key
%% opens it for that. Everybody else gets nothing of theirs, as if they were erased.
seal_carries(#{holders := Holders} = Seal) ->
    Seal#{holders := maps:map(fun(_, {ends, Own}) -> Own; (_, Own) -> Own end, Holders)}.

%% Where an erasure stands: `open` without one, {ends, When}, {erased, State, When}, or `closed` if this
%% program does not know what the row says.
seal_state(Keys) ->
    case [Entry || {Use, _, _} = Entry <- Keys, Use =:= ?ERASED orelse Use =:= ?ENDS] of
        [] -> open;
        [{?ENDS, 1, <<When:64, _/binary>>}] -> {ends, When};
        [{?ERASED, 1, <<State, When:64, _/binary>>}] when State =:= 1; State =:= 2 -> {erased, State, When};
        _ -> closed
    end.

%% The row of somebody who is closed from now on, as before again, and erased.
seal_ends(Holder, Keys, When) -> Keys ++ [{?ENDS, 1, <<When:64, (seal_unnamed(Holder))/binary>>}].
seal_back(Keys) -> lists:keydelete(?ENDS, 1, Keys).
seal_erased(Holder, Keys, State, When) ->
    [{?ERASED, 1, <<State, When:64, (seal_unnamed(Holder))/binary>>} | [Whole || <<3, _/binary>> <- [Holder], {?NAMES, _, _} = Whole <- Keys]].

seal_unnamed(<<2, _/binary>>) -> crypto:strong_rand_bytes(16);
seal_unnamed(<<3, _/binary>>) -> <<>>.

%% What the digest of a person comes from who is closed or erased, or `none`.
seal_hides(Keys) ->
    case [Text || {Use, _, Text} <- Keys, Use =:= ?ERASED orelse Use =:= ?ENDS] of
        [Text] when byte_size(Text) > 16 -> binary:part(Text, byte_size(Text), -16);
        _ -> none
    end.

%% The same person with another name.
seal_called(Keys, Name) -> lists:keyreplace(?NAMES, 1, Keys, {?NAMES, 1, Name}).

%% The same person after a leak. They get another key too, with the number of the service, so one
%% number says which keys a version needs.
seal_beside(#{number := Now}, Keys) -> lists:keyreplace(?SEALS, 1, Keys, {?SEALS, Now, crypto:strong_rand_bytes(32)}).

%% A row of `keys`, with the key for the rows of people or with the root.
seal_keep(Seal, Holder, Keys) ->
    Text = [<<Use, Number, (byte_size(Own)):16, Own/binary>> || {Use, Number, Own} <- Keys],
    seal_row(Seal, <<"keys">>, [Holder], Text, ?KEPT_TEXT).

seal_kept(Seal, Holder, Row) ->
    case seal_row_open(Seal, <<"keys">>, [Holder], Row) of
        error -> closed;
        Text ->
            Keys = seal_uses(Text),
            case Keys =:= closed orelse seal_state(Keys) =:= closed orelse not seal_whole(Holder, Keys) of
                true -> closed;
                false -> Keys
            end
    end.

%% Only a person has the random bytes, and only a person or a record can be closed or erased.
seal_whole(<<Sort, _/binary>>, Keys) ->
    More = case Sort of 2 -> 16; 3 -> 0; _ -> none end,
    lists:all(fun({?ENDS, _, Text}) -> byte_size(Text) - 8 =:= More; ({?ERASED, _, Text}) -> byte_size(Text) - 9 =:= More; (_) -> true end, Keys).

seal_uses(<<>>) -> [];
seal_uses(<<Use, Number, Size:16, Own:Size/binary, Rest/binary>>) when Use >= ?SEALS, Use =< ?ENDS; Use >= 128 ->
    case seal_uses(Rest) of closed -> closed; Keys -> [{Use, Number, Own} | Keys] end;
seal_uses(_) -> closed.

%% The row of the service.
seal_wrap(Root, Scope, Shape, Keys) ->
    [Number] = [Own || {?WRAPS, Own, _} <- Keys],
    [seal_mark(Root, Scope), seal_keep(seal_wrapping(Root, Scope, Shape, Number), seal_service(), Keys)].

%% The keys, or why there are none. Another root wraps them, or the row is `closed`: it belongs to a
%% program with other records, or somebody has changed it.
seal_unwrap(Root, Scope, Shape, [Mark, Row]) ->
    case seal_mark(Root, Scope) =:= Mark andalso Row of
        false -> other_root;
        <<Number, _/binary>> -> seal_kept(seal_wrapping(Root, Scope, Shape, Number), seal_service(), Row);
        _ -> closed
    end.

seal_wrapping(Root, Scope, Shape, Number) ->
    seal_sort(?WRAPS, [Scope, Shape], [{?WRAPS, Number, seal_mac(Root, [<<"aiv/root/wrap/1">>, Scope])}]).
seal_mark(Root, Scope) ->
    <<Mark:8/binary, _/binary>> = seal_mac(Root, [<<"aiv/root/mark/1">>, Scope]),
    Mark.

%% The same for whoever cannot go on without them. The root from before never opens the row here. Its
%% mark only says what has happened.
seal_opened(Ns, Scope, Shape, [Mark, _] = Row) ->
    [Root | Before] = seal_roots(Ns),
    case seal_unwrap(Root, Scope, Shape, Row) of
        [_ | _] = Keys -> Keys;
        closed -> throw({aiv_refused, closed});
        other_root ->
            throw({aiv_refused, case [seal_mark(Old, Scope) || Old <- Before] of [Mark] -> former_root; _ -> other_root end})
    end.

%% What the operator reads then.
seal_refused(Why, Ns) -> #{refused => Why, says => unicode:characters_to_binary(seal_refusal(Why, Ns))}.

seal_refusal(other_root, Ns) ->
    ["The root key in the file that AIV_KEY_FILE names is not the one that wraps the keys of ", Ns, ". Give the one with which it was deployed or last migrated. "
     "If that is this one, somebody has put older tables in the place of yours. Give no older key then, because after a leak it is the leaked one."];
seal_refusal(former_root, Ns) ->
    ["The second line of the file that AIV_KEY_FILE names has the root key that wraps the keys of ", Ns, ", and not the first one. If you are changing the key, run aivk migrate PROJECT --postgres ", Ns, ". "
     "If that is done already, somebody has put older tables in the place of yours. Bring back the ones from after the change then, and do not migrate, because after a leak the older key is the leaked one."];
seal_refusal(one_root, _) ->
    "aivk migrate needs both root keys in the file that AIV_KEY_FILE names, the new one in the first line and the one from before in the second.";
seal_refusal(same_root, Ns) ->
    ["The root key in the first line of the file that AIV_KEY_FILE names already wraps the keys of ", Ns, ". This change is done."];
seal_refusal(closed, _) -> "The keys of these records do not open for this program. Run aivk audit, which says why.".

seal_mac(Key, Parts) -> crypto:mac(hmac, sha256, Key, seal_bound(Parts)).

%% The keys of one sort, as the functions that seal take them.
seal_sort(Use, Scope, Keys) ->
    Seals = #{Number => seal_key(Key) || {Own, Number, Key} <- Keys, Own =:= Use},
    #{scope => Scope, number => lists:max(maps:keys(Seals)), seals => Seals}.

%% The keys as the host uses them. The rows of `keys` are bound to the shape of the program too. All
%% services with their people in the database have the same one, because their kinds can change. Any
%% other one follows from the type of the record, and no program with another type opens these rows.
%% The proof is public. PostgreSQL compares it for each
%% request, so it follows from the key for the digests: a service with another one would find no
%% row, and one that runs notices nothing when only the root changes.
seal_keys(Scope, Shape, Keys) ->
    {Index, Refers} = case [[Key || {Own, _, Key} <- Keys, Own =:= Use] || Use <- [?FINDS, ?REFERS]] of
        [[One], [Other]] -> {One, Other};
        _ -> error(seal)
    end,
    (seal_sort(?SEALS, Scope, Keys))#{people => seal_sort(?WRAPS, [Scope, Shape], Keys), index => Index, refers => Refers,
      proof => binary:encode_hex(seal_mac(Index, [<<"proof">>, Scope, Shape]), lowercase)}.

%% ---- XAES-256-GCM ----

%% The two answers that the page of the cipher publishes. Each program looks at them once, before
%% it seals or opens anything, so another library that computes something else stops it.
seal_known() ->
    Nonce = <<"ABCDEFGHIJKLMNOPQRSTUVWX">>,
    [begin
        Key = seal_key(binary:copy(<<Byte>>, 32)),
        Sealed = <<Nonce/binary, (binary:decode_hex(Answer))/binary>>,
        Sealed = seal_gcm(Key, Nonce, Bound, <<"XAES-256-GCM">>),
        <<"XAES-256-GCM">> = open_gcm(Key, Bound, Sealed)
    end || {Byte, Bound, Answer} <- [
        {1, <<>>, <<"ce546ef63c9cc60765923609b33a9a1974e96e52daf2fcf7075e2271">>},
        {3, <<"c2sp.org/XAES-256-GCM">>, <<"986ec1832593df5443a179437fd083bf3fdb41abd740a21f71eb769d">>}]],
    ok.

%% A key with what XAES adds to the two blocks from which each value gets a key of its own: the
%% subkey of CMAC, made once. It is a value and no state of a cipher, so processes can share it.
seal_key(Key) ->
    <<L:128>> = crypto:crypto_one_time(aes_256_ecb, Key, <<0:128>>, true),
    <<K1:128>> = <<((L bsl 1) bxor ((L bsr 127) * 16#87)):128>>,
    {Key, (K1 bsl 128) bor K1}.

seal_derive({Key, K1}, <<Context:12/binary, Nonce:12/binary>>) ->
    <<Blocks:256>> = <<1:16, $X, 0, Context/binary, 2:16, $X, 0, Context/binary>>,
    {crypto:crypto_one_time(aes_256_ecb, Key, <<(Blocks bxor K1):256>>, true), Nonce}.

seal_gcm(Key, Nonce, Bound, Text) ->
    {Own, Iv} = seal_derive(Key, Nonce),
    {Body, Tag} = crypto:crypto_one_time_aead(aes_256_gcm, Own, Iv, Text, Bound, 16, true),
    <<Nonce/binary, Body/binary, Tag/binary>>.

open_gcm(Key, Bound, <<Nonce:24/binary, Rest/binary>>) when byte_size(Rest) >= 16 ->
    Size = byte_size(Rest) - 16,
    <<Body:Size/binary, Tag:16/binary>> = Rest,
    {Own, Iv} = seal_derive(Key, Nonce),
    crypto:crypto_one_time_aead(aes_256_gcm, Own, Iv, Body, Bound, Tag, false);
open_gcm(_, _, _) -> error.

seal_text(Key, Nonce, Bound, Text) -> seal_gcm(Key, Nonce, seal_bound(Bound), Text).
seal_open(Key, Bound, Sealed) -> open_gcm(Key, seal_bound(Bound), Sealed).

seal_nonce() -> crypto:strong_rand_bytes(24).

%% What a seal is bound to, and what a keyed digest is made of, has one reading. Everything says
%% whether it is bytes or a list, and how many it has. Every number in it has 64 bits, these too:
%% with fewer a large one would read as a small one.
seal_bound(What) -> seal_bound(What, <<>>).
seal_bound(Bytes, Done) when is_binary(Bytes) -> <<Done/binary, $b, (byte_size(Bytes)):64, Bytes/binary>>;
seal_bound(List, Done) -> lists:foldl(fun seal_bound/2, <<Done/binary, $l, (length(List)):64>>, List).

%% A request, or another value of JSON, for a digest that is stored. It has this form for ever: no
%% release of OTP changes it, and the words that the host adds, such as `write`, keep their names.
%% A letter says what each value is, and the names of a map are in the order of their bytes.
seal_form(Text) when is_binary(Text) -> <<$t, Text/binary>>;
seal_form(Word) when is_atom(Word) -> <<$w, (atom_to_binary(Word))/binary>>;
seal_form(Number) when is_integer(Number) -> <<$i, (integer_to_binary(Number))/binary>>;
seal_form(Number) when is_float(Number) -> <<$f, Number:64/float>>;
seal_form(List) when is_list(List) -> [<<$l>> | [seal_form(One) || One <- List]];
seal_form(Tuple) when is_tuple(Tuple) -> [<<$u>> | [seal_form(One) || One <- tuple_to_list(Tuple)]];
seal_form(Map) -> [<<$m>> | lists:append([[Name, seal_form(One)] || {Name, One} <- lists:sort(maps:to_list(Map))])].

%% A size says at most the first four bits of a length. That costs less than an eighth, and 64
%% bytes at least.
seal_pad(Text) -> seal_pad(Text, 64).
seal_pad(Text, Least) ->
    Size = iolist_size(Text) + 4,
    [<<(Size - 4):32>>, Text, <<0:((max(Least, seal_rounded(Size)) - Size) * 8)>>].
seal_unpad(<<Size:32, Text:Size/binary, _/binary>>) -> Text.
seal_rounded(Size) when Size =< 64 -> 64;
seal_rounded(Size) ->
    Unit = 1 bsl (length(integer_to_list(Size - 1, 2)) - 4),
    (Size + Unit - 1) div Unit * Unit.

%% ---- the digests by which PostgreSQL finds a row ----

seal_index(#{index := Index}, Kind, Value) -> seal_mac(Index, [Kind, Value]).

seal_metadata(Seal, #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command) ->
    %% In a service with kinds of record two kinds can have the same key.
    Name = case Command of #{<<"kind">> := Tag} -> <<Tag/binary, 0, Key/binary>>; _ -> Key end,
    [seal_index(Seal, <<"request">>, Id), seal_index(Seal, <<"entity">>, Name), V + 1];
seal_metadata(_, _) -> error(seal).

%% ---- a row of a small table, and what the browser keeps for the service ----

%% `Kind` says what it is, and `Bound` to which row it belongs.
seal_row(Seal, Kind, Bound, Text) -> seal_row(Seal, Kind, Bound, Text, 64).
seal_row(#{number := Number, seals := Keys} = Seal, Kind, Bound, Text, Least) ->
    Sealed = seal_text(maps:get(Number, Keys), seal_nonce(), seal_place(Seal, Kind, Number, Bound), seal_pad(Text, Least)),
    <<Number, Sealed/binary>>.

seal_row_open(#{seals := Keys} = Seal, Kind, Bound, <<Number, Sealed/binary>>) when is_map_key(Number, Keys) ->
    case seal_open(maps:get(Number, Keys), seal_place(Seal, Kind, Number, Bound), Sealed) of
        error -> error;
        Text -> seal_unpad(Text)
    end;
seal_row_open(_, _, _, _) -> error.

seal_place(#{scope := Scope}, Kind, Number, Bound) -> [Kind, Scope, <<Number:64>> | Bound].

%% The same text always gives the same seal, for a link in a page. The nonce is a keyed digest of
%% every byte that is sealed or bound, so two texts share one as seldom as two random ones do. The
%% length is not rounded: it is the same for all.
seal_same(#{number := Number, seals := Keys} = Seal, Kind, Bound, Text) ->
    Place = seal_place(Seal, Kind, Number, Bound),
    <<Nonce:24/binary, _/binary>> = seal_index(Seal, <<"same">>, [Place, Text]),
    <<Number, (seal_text(maps:get(Number, Keys), Nonce, Place, Text))/binary>>.

seal_same_open(#{seals := Keys} = Seal, Kind, Bound, <<Number, Sealed/binary>>) when is_map_key(Number, Keys) ->
    seal_open(maps:get(Number, Keys), seal_place(Seal, Kind, Number, Bound), Sealed);
seal_same_open(_, _, _, _) -> error.

%% ---- one version of a record ----

%% What the ledger keeps of a command: what the host says about it, and the part with the fields of
%% the program. A command has its request itself in `asked`, and its version only the digest. The
%% salt belongs to that, and the queue and the followers know a commit by the first text. So
%% whoever seals a version again passes both on as they are, and never writes them anew.
seal_texts(#{<<"value">> := Value} = Command) ->
    [Told, {_, _, Part}] = seal_texts(Command, [{[], Value}]),
    [Told, Part].

%% The same for a version with parts about people: for each list of holders the fields of its part.
seal_texts(Command, Values) ->
    Parts = [{Holders, seal_names(Value), iolist_to_binary([crypto:strong_rand_bytes(16), json:encode(Value)])} || {Holders, Value} <- Values],
    Told = case maps:remove(<<"value">>, Command) of
        #{<<"asked">> := Request} = About -> About#{<<"asked">> := seal_asked(Parts, Request)};
        About -> About
    end,
    [iolist_to_binary(json:encode(Told)) | Parts].

%% With the salts of all parts in their order. One that is gone took its salt along.
seal_asked(Parts, Request) ->
    Salts = [Salt || <<Salt:16/binary, _/binary>> <- case Parts of [_ | _] -> [Part || {_, _, Part} <- Parts]; _ -> [Parts] end],
    binary:encode_hex(seal_mac(iolist_to_binary(Salts), seal_form(Request)), lowercase).

%% The names of the fields in the head. A program without a type has none to name, and its value
%% can have any number of them.
seal_names(Value) ->
    case aiv_shape() of <<"raw">> -> []; _ -> lists:sort(maps:keys(Value)) end.

seal_frame(Seal, Position, Command) -> seal_frame(Seal, Position, Command, seal_texts(Command)).

seal_frame(Seal, Position, #{<<"value">> := Value} = Command, [About, Fields]) when is_binary(Fields) ->
    seal_frame(Seal, Position, Command, [About, {[], seal_names(Value), Fields}]);
seal_frame(#{number := Number, seals := Keys} = Seal, Position, #{<<"value">> := _} = Command, [About | Parts]) ->
    true = lists:sum([byte_size(About) | [byte_size(Fields) || {_, _, Fields} <- Parts]]) =< ?MAX_FRAME,
    ok = seal_laid(Parts),
    [Request, Entity, Revision] = Row = seal_metadata(Seal, Command),
    Nonce = seal_nonce(),
    Sealed = [seal_text(seal_holds(Seal, Number, Holders), seal_nonce(), seal_part(Seal, Number, Position, Row, Nonce, Holders, Names), seal_pad(Fields))
              || {Holders, Names, Fields} <- Parts],
    Told = [[byte_size(Part), [binary:encode_hex(Holder, lowercase) || Holder <- Holders], Names] || {Part, {Holders, Names, _}} <- lists:zip(Sealed, Parts)],
    Lies = iolist_to_binary(json:encode(Told)),
    Text = seal_pad([<<(byte_size(Lies)):32>>, Lies, About]),
    Size = iolist_size(Text) + 40,
    Head = seal_text(maps:get(Number, Keys), Nonce, seal_head(Seal, Number, Position, Row, Size), Text),
    [Request, Entity, Revision, iolist_to_binary([<<Number, Size:24>>, Head | Sealed])];
seal_frame(_, _, _, _) -> error(seal).

%% Whether these parts have one reading.
seal_laid([_ | _] = Parts) ->
    {All, Names, _} = lists:unzip3(Parts),
    true = All =:= lists:usort(All) andalso Names =:= [lists:sort(Own) || Own <- Names],
    true = length(lists:append(Names)) =:= length(lists:usort(lists:append(Names))),
    true = lists:all(fun([]) -> true; ([<<Sort, _:16/binary>>]) -> Sort =:= 2 orelse Sort =:= 3; (_) -> false end, All),
    ok.

%% The key of a part, or `erased` if nobody gets it. The key of a person has the number of the version
%% too, or it is another one.
seal_holds(#{seals := Keys}, Number, []) when is_map_key(Number, Keys) -> map_get(Number, Keys);
seal_holds(Seal, Number, [Holder]) ->
    case Seal of
        #{holders := #{Holder := {Number, Key}}} -> Key;
        #{holders := #{Holder := erased}} -> erased;
        #{holders := #{Holder := {ends, _}}} -> erased;
        _ -> error(seal)
    end;
seal_holds(_, _, _) -> error(seal).

seal_head(Seal, Number, Position, Row, Size) ->
    seal_place(Seal, <<"head">>, Number, [<<Size:64>> | seal_version(Position, Row)]).

%% A part belongs to one head, to its holders and to the fields that this head names.
seal_part(Seal, Number, Position, Row, Nonce, Holders, Names) ->
    seal_place(Seal, <<"part">>, Number, [Nonce, Holders, Names | seal_version(Position, Row)]).

seal_version(Position, [Request, Entity, Revision])
        when byte_size(Request) =:= 32, byte_size(Entity) =:= 32,
             Revision > 0, Revision =< 9223372036854775807 ->
    [<<Position:64>>, Request, Entity, <<Revision:64>>].

%% The head alone. `Whole` is the size of the version, and `Start` its first bytes with the whole
%% head in them.
open_head(#{seals := Keys} = Seal, Position, [Request, Entity, Revision, Whole, <<Number, Size:24, Head:Size/binary, _/binary>>])
        when is_map_key(Number, Keys) ->
    Text = seal_unpad(seal_open(maps:get(Number, Keys), seal_head(Seal, Number, Position, [Request, Entity, Revision], Size), Head)),
    <<Length:32, Lies:Length/binary, About/binary>> = Text,
    %% An entry with anything else in it ends this.
    Parts = [{[binary:decode_hex(Holder) || Holder <- Holders], Names, Rest} || [Rest, Holders, Names] <:- json:decode(Lies)],
    ok = seal_laid(Parts),
    Whole = 4 + Size + lists:sum([Rest || {_, _, Rest} <- Parts]),
    {Parts, About};
open_head(_, _, _) -> error(seal).

%% The parts of a version for which `Wanted` says yes, each as its text. `Parts` is what the head
%% says. Only what is wanted needs a key. A part of somebody who is erased is `erased`, and one that
%% does not open is damage.
open_parts(Seal, Position, [Request, Entity, Revision, <<Number, Size:24, Nonce:24/binary, _/binary>> = Frame], Parts, Wanted) ->
    Open = fun(Holders, Names, Part) ->
        case seal_holds(Seal, Number, Holders) of
            erased -> erased;
            Key ->
                case seal_open(Key, seal_part(Seal, Number, Position, [Request, Entity, Revision], Nonce, Holders, Names), Part) of
                    error -> error(seal);
                    Text -> seal_unpad(Text)
                end
        end
    end,
    {Opened, _} = lists:mapfoldl(fun({Holders, Names, Own}, At) ->
        {[{Holders, Names, Open(Holders, Names, binary:part(Frame, At, Own))} || Wanted(Holders, Names)], At + Own}
    end, 4 + Size, Parts),
    lists:append(Opened);
open_parts(_, _, _, _, _) -> error(seal).

%% The fields in these parts. What was about somebody who is erased is there and says nothing.
open_value(Parts) ->
    lists:foldl(fun
        ({_, Names, erased}, Value) -> maps:merge(Value, maps:from_keys(Names, null));
        ({_, Names, <<_:16/binary, Json/binary>>}, Value) ->
            Own = json:decode(Json),
            Names = seal_names(Own),
            maps:merge(Value, Own)
    end, #{}, Parts).

open_frame(Seal, Position, [Request, Entity, Revision, Frame] = Version) when byte_size(Frame) =< ?MAX_SEALED ->
    {Parts, About} = open_head(Seal, Position, [Request, Entity, Revision, byte_size(Frame), Frame]),
    Opened = open_parts(Seal, Position, Version, Parts, fun(_, _) -> true end),
    Command = (json:decode(About))#{<<"value">> => open_value(Opened)},
    ok = ?STORED(Command),
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    {Command, seal_told([About | Opened])};
open_frame(_, _, _) -> error(seal).

%% A version whose fields are all about nobody has their text alone.
seal_told([About, {[], _, Fields}]) when is_binary(Fields) -> [About, Fields];
seal_told(Texts) -> Texts.

%% The same version for whoever seals it again. Nobody can seal the part of somebody who is erased,
%% so its fields say nothing from here on, and that is about nobody.
seal_settled([About | Parts] = Texts) ->
    case lists:partition(fun(Part) -> is_tuple(Part) andalso element(3, Part) =:= erased end, Parts) of
        {[], _} -> Texts;
        {Gone, Left} ->
            {<<Salt:16/binary, Json/binary>>, Others} = case Left of
                [{[], _, Own} | Rest] -> {Own, Rest};
                _ -> {<<(crypto:strong_rand_bytes(16))/binary, "{}">>, Left}
            end,
            Value = maps:merge(json:decode(Json), maps:from_keys(lists:append([Names || {_, Names, _} <- Gone]), null)),
            seal_told([About, {[], seal_names(Value), iolist_to_binary([Salt, json:encode(Value)])} | Others])
    end.
