%% How the service seals what it stores. Only the trusted host sees key material.
%%
%%   sealed    nonce 24, text, tag 16. XAES-256-GCM (https://c2sp.org/XAES-256-GCM)
%%   row       number of the key 1, sealed
%%   version   number of the key 1, size of the head 3, head, part. Both of these are sealed
%%
%% The head of a version says who wrote it and when, and for each part its size, its holders and
%% the names of its fields. No field of the program is in it, so a list opens the head alone. The
%% fields stand in a part. One without holders is about nobody, and the key of the service opens
%% it. So far each version has this one part, and anything else is refused.
%%
%% A text is rounded up before it is sealed, so its size says little.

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
%% service reads the row, and the service never writes it.
%%
%%   keys      holder 17, mark 8, sealed
%%   text      for each key what it is for 1, its number 1, its size 2, the key
%%
%% The mark says which root wraps the row, so no root is ever tried. It follows from the root and
%% tells nothing about it.

%% Whose keys a row has: a byte for the sort of holder and 16 that say which one. The service is
%% the only holder so far.
seal_service() -> <<1, 0:128>>.

%% What a key is for. The last one makes the reference to a person, and it never changes: not with
%% another root, not after a leak. With another one the author of an old record would be nobody
%% any more, and could count as their own reviewer.
-define(SEALS, 1).
-define(FINDS, 2).
-define(REFERS, 3).

%% The one place that reads the root key. The approved policy names the environment variable,
%% never the secret. No default, password or fallback.
seal_root(Env) ->
    ok = seal_known(),
    try <<_:32/binary>> = binary:decode_hex(list_to_binary(os:getenv(Env)))
    catch error:_ -> throw({aiv_refused, no_root}) end.

%% Where values belong: a namespace, one of its primaries or a directory of files.
seal_scope(Place) -> iolist_to_binary(seal_bound(Place)).

%% New keys, for a new namespace or after a leak. A value says by its number, from 1 to 255, which
%% one seals it. No value keeps an old one, so the numbers can begin again.
seal_new() -> seal_renew([{?SEALS, 0, <<>>}, {?REFERS, 1, crypto:strong_rand_bytes(32)}]).
seal_renew(Keys) ->
    [Last] = [Number || {?SEALS, Number, _} <- Keys],
    [{Use, Last rem 255 + 1, crypto:strong_rand_bytes(32)} || Use <- [?SEALS, ?FINDS]] ++ [Own || {?REFERS, _, _} = Own <- Keys].

%% The row is bound to the shape of the program too, so no program with other records opens it.
seal_wrap(Root, Scope, Shape, Keys) ->
    Text = [<<Use, Number, (byte_size(Key)):16, Key/binary>> || {Use, Number, Key} <- Keys],
    [seal_mark(Root, Scope), seal_text(seal_wrapping(Root, Scope), seal_nonce(), seal_wrapped(Scope, Shape), seal_pad(Text))].

%% The keys, or why there are none. Another root wraps them, or the row is `closed`: it belongs to a
%% program with other records, or somebody has changed it.
seal_unwrap(Root, Scope, Shape, [Mark, Sealed]) ->
    case seal_mark(Root, Scope) =:= Mark andalso seal_open(seal_wrapping(Root, Scope), seal_wrapped(Scope, Shape), Sealed) of
        false -> other_root;
        error -> closed;
        Text -> [{Use, Number, Key} || <<Use, Number, Size:16, Key:Size/binary>> <= seal_unpad(Text)]
    end.

%% The same for whoever cannot go on without them, and what the operator reads then.
seal_opened(Root, Scope, Shape, Row) ->
    case seal_unwrap(Root, Scope, Shape, Row) of
        [_ | _] = Keys -> Keys;
        Why -> throw({aiv_refused, Why})
    end.

seal_refusal(no_root, Env) -> ["Supply 32 random bytes as 64 hexadecimal digits in ", Env, "."];
seal_refusal(other_root, Env) ->
    ["The key in ", Env, " is not the one that wraps the keys of these records. Give the one with which they were deployed or last migrated."];
seal_refusal(closed, _) -> "The keys of these records do not open for this program. Run aivk audit, which says why.".

seal_wrapped(Scope, Shape) -> [<<"keys">>, Scope, Shape, seal_service()].
seal_wrapping(Root, Scope) -> seal_key(seal_mac(Root, [<<"aiv/root/wrap/1">>, Scope])).
seal_mark(Root, Scope) ->
    <<Mark:8/binary, _/binary>> = seal_mac(Root, [<<"aiv/root/mark/1">>, Scope]),
    Mark.

seal_mac(Key, Parts) -> crypto:mac(hmac, sha256, Key, seal_bound(Parts)).

%% The keys as the host uses them. The proof is public. PostgreSQL compares it for each request, so
%% it follows from the key for the digests: a service with another one would find no row, and one
%% that runs notices nothing when only the root changes.
seal_keys(Scope, Shape, Keys) ->
    Seals = #{Number => seal_key(Key) || {?SEALS, Number, Key} <- Keys},
    [[Index], [Refers]] = [[Key || {Own, _, Key} <- Keys, Own =:= Use] || Use <- [?FINDS, ?REFERS]],
    #{scope => Scope, number => lists:max(maps:keys(Seals)), seals => Seals, index => Index, refers => Refers,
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
%% whether it is bytes or a list, and how many it has.
seal_bound(Bytes) when is_binary(Bytes) -> [<<$b, (byte_size(Bytes)):32>>, Bytes];
seal_bound(List) -> [<<$l, (length(List)):32>> | [seal_bound(One) || One <- List]].

%% A size says at most the first four bits of a length. That costs less than an eighth, and 64
%% bytes at least.
seal_pad(Text) ->
    Size = iolist_size(Text) + 4,
    [<<(Size - 4):32>>, Text, <<0:((seal_rounded(Size) - Size) * 8)>>].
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
    [seal_index(Seal, <<"request">>, Id), seal_index(Seal, <<"entity">>, Name), V + 1].

%% ---- a row of a small table, and what the browser keeps for the service ----

%% `Kind` says what it is, and `Bound` to which row it belongs.
seal_row(#{number := Number, seals := Keys} = Seal, Kind, Bound, Text) ->
    Sealed = seal_text(maps:get(Number, Keys), seal_nonce(), seal_place(Seal, Kind, Number, Bound), seal_pad(Text)),
    <<Number, Sealed/binary>>.

seal_row_open(#{seals := Keys} = Seal, Kind, Bound, <<Number, Sealed/binary>>) when is_map_key(Number, Keys) ->
    case seal_open(maps:get(Number, Keys), seal_place(Seal, Kind, Number, Bound), Sealed) of
        error -> error;
        Text -> seal_unpad(Text)
    end;
seal_row_open(_, _, _, _) -> error.

seal_place(#{scope := Scope}, Kind, Number, Bound) -> [Kind, Scope, <<Number>> | Bound].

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

%% What the ledger keeps of a command: what the host says about it, and the fields of the program.
%% The queue and the followers know a commit by these bytes. So whoever seals a version again
%% passes them on as they are, and never writes them anew.
seal_texts(Command) ->
    {Value, About} = maps:take(<<"value">>, Command),
    [iolist_to_binary(json:encode(About)), iolist_to_binary(json:encode(Value))].

%% The names of the fields in the head. A program without a type has none to name, and its value
%% can have any number of them.
seal_names(Value) ->
    case aiv_shape() of <<"raw">> -> []; _ -> lists:sort(maps:keys(Value)) end.

seal_frame(Seal, Position, Command) -> seal_frame(Seal, Position, Command, seal_texts(Command)).

seal_frame(#{number := Number, seals := Keys} = Seal, Position, #{<<"value">> := Value} = Command, [About, Fields]) ->
    true = byte_size(About) + byte_size(Fields) =< ?MAX_FRAME,
    [Request, Entity, Revision] = Row = seal_metadata(Seal, Command),
    {Key, Names, Nonce} = {maps:get(Number, Keys), seal_names(Value), seal_nonce()},
    Part = seal_text(Key, seal_nonce(), seal_part(Seal, Number, Position, Row, Nonce, Names), seal_pad(Fields)),
    Parts = iolist_to_binary(json:encode([[byte_size(Part), [], Names]])),
    Text = seal_pad([<<(byte_size(Parts)):32>>, Parts, About]),
    Size = iolist_size(Text) + 40,
    Head = seal_text(Key, Nonce, seal_head(Seal, Number, Position, Row, Size), Text),
    [Request, Entity, Revision, <<Number, Size:24, Head/binary, Part/binary>>].

seal_head(Seal, Number, Position, Row, Size) ->
    seal_place(Seal, <<"head">>, Number, [<<Size:24>> | seal_version(Position, Row)]).

%% A part belongs to one head, and to the fields that this head names.
seal_part(Seal, Number, Position, Row, Nonce, Names) ->
    seal_place(Seal, <<"part">>, Number, [Nonce, [], Names | seal_version(Position, Row)]).

seal_version(Position, [Request, Entity, Revision])
        when byte_size(Request) =:= 32, byte_size(Entity) =:= 32,
             Revision > 0, Revision =< 9223372036854775807 ->
    [<<Position:64>>, Request, Entity, <<Revision:64>>].

%% The head alone. `Whole` is the size of the version, and `Start` its first bytes with the whole
%% head in them.
open_head(#{seals := Keys} = Seal, Position, [Request, Entity, Revision, Whole, <<Number, Size:24, Head:Size/binary, _/binary>>]) ->
    Text = seal_unpad(seal_open(maps:get(Number, Keys), seal_head(Seal, Number, Position, [Request, Entity, Revision], Size), Head)),
    <<Length:32, Parts:Length/binary, About/binary>> = Text,
    [[Rest, [], Names]] = json:decode(Parts),
    Whole = 4 + Size + Rest,
    {Names, About}.

open_frame(#{seals := Keys} = Seal, Position, [Request, Entity, Revision, Frame]) when byte_size(Frame) =< ?MAX_SEALED ->
    Row = [Request, Entity, Revision],
    {Names, About} = open_head(Seal, Position, Row ++ [byte_size(Frame), Frame]),
    <<Number, Size:24, Head:Size/binary, Part/binary>> = Frame,
    Bound = seal_part(Seal, Number, Position, Row, binary:part(Head, 0, 24), Names),
    Fields = seal_unpad(seal_open(maps:get(Number, Keys), Bound, Part)),
    Value = json:decode(Fields),
    Names = seal_names(Value),
    Command = (json:decode(About))#{<<"value">> => Value},
    ok = ?STORED(Command),
    Row = seal_metadata(Seal, Command),
    {Command, [About, Fields]}.
