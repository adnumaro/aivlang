%% PostgreSQL extended query protocol for generated service and operator SQL.
%% Only generated statements reach Parse. Values travel in Bind, never in SQL.
%% The caller must discard this connection on every failure, including when
%% the peer disconnects before acknowledging COMMIT. Never expose ErrorResponse.
-define(AIV_PG_FIELD, 1310720).  %% One sealed version, see MAX_SEALED.
-define(AIV_PG_ITEMS, 65536).
%% Transfer binds sixteen maximum frames, two arrays of indexes and revisions.
-define(AIV_PG_BIND, 21 * 1024 * 1024).
-define(AIV_PG_ROW, 3 * 1024 * 1024).

%% Statements that one connection remembers. Later ones, and longer ones,
%% are parsed on every use instead of growing the memory of the connection.
-define(AIV_PG_KNOWN, 64).
-define(AIV_PG_KNOWN_SQL, 16384).

%% Known maps the complete text of each statement that this connection has
%% prepared to its name and parameter types. It must die with the connection.
%% A known statement costs one round trip. Any other costs two, and is
%% prepared under a name only when the caller gives it a label.
aiv_pg_query(Conn, Known, Label, Sql, Params) ->
    try
        true = is_binary(Sql) andalso byte_size(Sql) > 0 andalso byte_size(Sql) =< 1048576,
        nomatch = binary:match(Sql, <<0>>),
        Count = length(Params),
        true = Count =< 32,
        true = lists:sum([length(A) || A <- Params, is_list(A)]) =< ?AIV_PG_ITEMS,
        {Name, Types, Next} = case Known of
            #{Sql := {Old, Seen}} -> {Old, Seen, Known};
            _ ->
                New = aiv_pg_query_name(Known, Label, Sql),
                Described = aiv_pg_query_parse(Conn, New, Sql),
                {New, Described, case New of
                    <<>> -> Known;
                    _ -> Known#{Sql => {New, Described}}
                end}
        end,
        Arguments = aiv_pg_query_args(Types, Params),
        %% One binary format code applies to all parameters, another to
        %% every result column. Execute the unnamed portal once, then Sync.
        %% Describe the portal every time instead of remembering columns. A
        %% prepared FETCH keeps the columns of the cursor it was parsed with.
        ok = aiv_pg_send(Conn, [
            aiv_pg_query_msg($B, [<<0>>, Name, <<0,1:16,1:16,Count:16>>, Arguments, <<1:16,1:16>>]),
            aiv_pg_query_msg($D, <<$P,0>>),
            aiv_pg_query_msg($E, <<0,0:32>>),
            aiv_pg_query_msg($S, <<>>)
        ]),
        {$2, <<>>} = aiv_pg_query_recv(Conn),
        Columns = aiv_pg_query_described(Conn, 1),
        {aiv_pg_query_rows(Conn, Sql, Columns, [], 0, 16 * ?AIV_PG_ROW), Next}
    catch _:_ -> error(aiv_pg_query_failed) end.

%% The digest covers the complete text, so another text gets another name.
%% PostgreSQL keeps 63 bytes of a name.
aiv_pg_query_name(Known, Label, Sql) when is_binary(Label),
        map_size(Known) < ?AIV_PG_KNOWN, byte_size(Sql) =< ?AIV_PG_KNOWN_SQL ->
    <<Digest:16/binary, _/binary>> = crypto:hash(sha256, Sql),
    Name = <<Label/binary, $_, (binary:encode_hex(Digest, lowercase))/binary>>,
    aiv_pg_name(Name);
aiv_pg_query_name(_, _, _) -> <<>>.

%% Infer parameter types in the actual statement context. Describe the
%% statement before choosing any binary encodings, and refuse unsupported
%% columns before anything runs.
aiv_pg_query_parse(Conn, Name, Sql) ->
    ok = aiv_pg_send(Conn, [
        aiv_pg_query_msg($P, [Name, 0, Sql, <<0,0:16>>]),
        aiv_pg_query_msg($D, [$S, Name, 0]),
        aiv_pg_query_msg($H, <<>>)
    ]),
    {$1, <<>>} = aiv_pg_query_recv(Conn),
    {$t, <<Count:16, Types/binary>>} = aiv_pg_query_recv(Conn),
    true = Count =< 32 andalso byte_size(Types) =:= Count * 4,
    _ = aiv_pg_query_described(Conn, 0),
    Types.

aiv_pg_query_described(Conn, Format) ->
    case aiv_pg_query_recv(Conn) of
        {$n, <<>>} -> [];
        {$T, <<N:16, Description/binary>>} when N =< 32 ->
            aiv_pg_query_columns(N, Description, Format)
    end.

aiv_pg_query_msg(Tag, Body) ->
    Size = iolist_size(Body) + 4,
    true = Size =< case Tag of $B -> ?AIV_PG_BIND; _ -> ?AIV_PG_ROW end,
    [<<Tag,Size:32>>, Body].

%% Notices and parameter status changes may occur between protocol messages.
%% Bound the number skipped and never send their contents to a log.
aiv_pg_query_recv(Conn) -> aiv_pg_query_recv(Conn, 8).
aiv_pg_query_recv(Conn, Left) ->
    case aiv_pg_recv(Conn) of
        {Tag,_} when Left > 0, (Tag =:= $N orelse Tag =:= $S) ->
            aiv_pg_query_recv(Conn, Left - 1);
        {$E,_} -> error(aiv_pg_query_failed);
        Message -> Message
    end.

%% Closed set of built-in OIDs. Array headers carry the element OID, not
%% the parameter OID. Never create an atom from a returned column name.
aiv_pg_query_type(16) -> bool;
aiv_pg_query_type(17) -> bytea;
aiv_pg_query_type(19) -> name;
aiv_pg_query_type(20) -> int8;
aiv_pg_query_type(21) -> int2;
aiv_pg_query_type(23) -> int4;
aiv_pg_query_type(25) -> text;
aiv_pg_query_type(26) -> oid;
aiv_pg_query_type(1042) -> text; % bpchar
aiv_pg_query_type(1043) -> text; % varchar
aiv_pg_query_type(1000) -> {array,16};
aiv_pg_query_type(1001) -> {array,17};
aiv_pg_query_type(1003) -> {array,19};
aiv_pg_query_type(1005) -> {array,21};
aiv_pg_query_type(1007) -> {array,23};
aiv_pg_query_type(1009) -> {array,25};
aiv_pg_query_type(1016) -> {array,20};
aiv_pg_query_type(1028) -> {array,26};
aiv_pg_query_type(2278) -> void.

aiv_pg_query_args(<<>>, []) -> [];
aiv_pg_query_args(<<Oid:32, Rest/binary>>, [Arg|More]) ->
    [aiv_pg_query_field(aiv_pg_query_type(Oid), Arg) | aiv_pg_query_args(Rest, More)].

aiv_pg_query_field(_, nil) -> <<-1:32/signed>>;
aiv_pg_query_field({array,Oid}, []) ->
    <<12:32,0:32,0:32,Oid:32>>;
aiv_pg_query_field({array,Oid}, Items) when is_list(Items), length(Items) =< ?AIV_PG_ITEMS ->
    Type = aiv_pg_query_type(Oid),
    Nulls = case lists:member(nil, Items) of true -> 1; false -> 0 end,
    %% Keep large frames as iodata. Do not copy the whole transfer batch.
    Elements = [aiv_pg_query_field(Type, Item) || Item <- Items],
    Size = 20 + iolist_size(Elements),
    true = Size =< ?AIV_PG_BIND,
    [<<Size:32,1:32,Nulls:32,Oid:32,(length(Items)):32,1:32>>, Elements];
aiv_pg_query_field(Type, Arg) ->
    Data = aiv_pg_query_encode(Type, Arg),
    true = byte_size(Data) =< ?AIV_PG_FIELD,
    [<<(byte_size(Data)):32>>, Data].

aiv_pg_query_encode(bool, false) -> <<0>>;
aiv_pg_query_encode(bool, true) -> <<1>>;
aiv_pg_query_encode(int2, V) -> aiv_pg_query_int(V, 16);
aiv_pg_query_encode(int4, V) -> aiv_pg_query_int(V, 32);
aiv_pg_query_encode(int8, V) -> aiv_pg_query_int(V, 64);
aiv_pg_query_encode(oid, V) when is_integer(V), V >= 0, V < 1 bsl 32 -> <<V:32>>;
aiv_pg_query_encode(bytea, V) when is_binary(V) -> V;
aiv_pg_query_encode(name, V) when byte_size(V) =< 63 -> aiv_pg_query_text(V);
aiv_pg_query_encode(text, V) -> aiv_pg_query_text(V).

%% Bit syntax alone would silently truncate an out-of-range parameter.
aiv_pg_query_int(V, Bits) when is_integer(V) ->
    Bytes = <<V:Bits/signed>>,
    <<V:Bits/signed>> = Bytes,
    Bytes.

aiv_pg_query_text(V) when is_binary(V), byte_size(V) =< ?AIV_PG_FIELD ->
    nomatch = binary:match(V, <<0>>),
    V = unicode:characters_to_binary(V),
    V.

%% Statement Describe always reports format 0. Bind selects format 1, and
%% the portal reports it.
aiv_pg_query_columns(0, <<>>, _) -> [];
aiv_pg_query_columns(N, Description, Format) when N > 0 ->
    [Name, <<_:32,_:16,Oid:32,_:16,_:32,Format:16,Rest/binary>>] =
        binary:split(Description, <<0>>),
    true = byte_size(Name) =< 63,
    [aiv_pg_query_type(Oid) | aiv_pg_query_columns(N - 1, Rest, Format)].

%% Keep the existing sixteen-row byte budget while admitting larger sets
%% of small lock, routing, subscription and dispatch rows. Charge a minimum
%% for each row and field even when every value is NULL.
aiv_pg_query_rows(Conn, Sql, Columns, Rows, N, Remaining) ->
    case aiv_pg_query_recv(Conn) of
        {$D, <<Fields:16, Data/binary>>} when Fields > 0, Fields =:= length(Columns),
                N < ?AIV_PG_ITEMS, byte_size(Data) =< ?AIV_PG_ROW ->
            Left = Remaining - max(64 + Fields * 32, byte_size(Data)),
            true = Left >= 0,
            {Row, Budget} = aiv_pg_query_row(Columns, Data, Left),
            aiv_pg_query_rows(Conn, Sql, Columns, [Row|Rows], N + 1, Budget);
        {$C, Tag} when byte_size(Tag) =< 64 ->
            {$Z, <<State>>} = aiv_pg_query_recv(Conn),
            true = State =:= $I orelse State =:= $T,
            Count = aiv_pg_query_count(Sql, Tag, State, N),
            true = Columns =:= [] orelse N =:= Count,
            #{rows => lists:reverse(Rows), num_rows => Count}
    end.

aiv_pg_query_row([], <<>>, Budget) -> {[], Budget};
aiv_pg_query_row([Type|Types], Data, Budget) ->
    {Value, Rest, Left} = case Data of
        <<-1:32/signed, More/binary>> -> {nil, More, Budget};
        <<Size:32, Field:Size/binary, More/binary>> when Size =< ?AIV_PG_FIELD ->
            %% Array elements occupy list cells even for a four-byte NULL.
            %% Charge the declared count before constructing any of them.
            Cost = case {Type, Field} of
                {{array,_}, <<1:32,_:64,N:32,_/binary>>} -> 64 * N;
                _ -> 0
            end,
            true = Cost =< Budget,
            {aiv_pg_query_decode(Type, Field), More, Budget - Cost}
    end,
    {Tail, Remaining} = aiv_pg_query_row(Types, Rest, Left),
    {[Value | Tail], Remaining}.

aiv_pg_query_decode(bool, <<0>>) -> false;
aiv_pg_query_decode(bool, <<1>>) -> true;
aiv_pg_query_decode(int2, <<V:16/signed>>) -> V;
aiv_pg_query_decode(int4, <<V:32/signed>>) -> V;
aiv_pg_query_decode(int8, <<V:64/signed>>) -> V;
aiv_pg_query_decode(oid, <<V:32>>) -> V;
aiv_pg_query_decode(bytea, V) -> V;
aiv_pg_query_decode(name, V) when byte_size(V) =< 63 -> aiv_pg_query_text(V);
aiv_pg_query_decode(text, V) -> aiv_pg_query_text(V);
aiv_pg_query_decode({array,Oid}, <<0:32,0:32,Oid:32>>) -> [];
aiv_pg_query_decode({array,Oid}, <<1:32,Nulls:32,Oid:32,N:32,1:32,Data/binary>>)
        when Nulls =< 1, N =< ?AIV_PG_ITEMS ->
    aiv_pg_query_elements(aiv_pg_query_type(Oid), Nulls, N, Data, []);
aiv_pg_query_decode(void, <<>>) -> nil.

%% The host represents one-based vectors as lists. Reject other dimensions,
%% mismatched element OIDs, invalid lengths and unconsumed bytes.
aiv_pg_query_elements(_, _, 0, <<>>, Acc) -> lists:reverse(Acc);
aiv_pg_query_elements(Type, 1, N, <<-1:32/signed,Rest/binary>>, Acc) when N > 0 ->
    aiv_pg_query_elements(Type, 1, N-1, Rest, [nil|Acc]);
aiv_pg_query_elements(Type, Nulls, N, <<Size:32,V:Size/binary,Rest/binary>>, Acc)
        when N > 0, Size =< ?AIV_PG_FIELD ->
    aiv_pg_query_elements(Type, Nulls, N-1, Rest, [aiv_pg_query_decode(Type, V)|Acc]).

%% COMMIT in an aborted transaction can complete as ROLLBACK. Require the
%% exact transaction command and the corresponding ReadyForQuery state.
aiv_pg_query_count(<<"BEGIN">>, <<"BEGIN",0>>, $T, 0) -> 0;
aiv_pg_query_count(<<"COMMIT">>, <<"COMMIT",0>>, $I, 0) -> 0;
aiv_pg_query_count(<<"ROLLBACK">>, <<"ROLLBACK",0>>, $I, 0) -> 0;
aiv_pg_query_count(Sql, Tag, _, N)
        when Sql =/= <<"BEGIN">>, Sql =/= <<"COMMIT">>, Sql =/= <<"ROLLBACK">> ->
    case Tag of
        <<"SELECT ", Count/binary>> -> N = aiv_pg_query_number(Count);
        <<"FETCH ", Count/binary>> -> N = aiv_pg_query_number(Count);
        <<"INSERT 0 ", Count/binary>> -> aiv_pg_query_number(Count);
        <<"UPDATE ", Count/binary>> -> aiv_pg_query_number(Count);
        <<"DELETE ", Count/binary>> -> aiv_pg_query_number(Count);
        _ when N =:= 0 ->
            true = lists:member(Tag, [
                <<"SET",0>>, <<"LOCK TABLE",0>>, <<"DECLARE CURSOR",0>>, <<"CLOSE CURSOR",0>>,
                <<"CREATE SCHEMA",0>>, <<"CREATE TABLE",0>>, <<"CREATE INDEX",0>>,
                <<"CREATE POLICY",0>>, <<"ALTER TABLE",0>>, <<"GRANT",0>>, <<"REVOKE",0>>,
                <<"DROP SCHEMA",0>>, <<"DROP TABLE",0>>, <<"VACUUM",0>>,
                <<"LISTEN",0>>, <<"UNLISTEN",0>>
            ]),
            0
    end.

aiv_pg_query_number(Count) ->
    [Value, <<>>] = binary:split(Count, <<0>>),
    N = binary_to_integer(Value),
    true = N >= 0 andalso N < 1 bsl 63,
    Value = integer_to_binary(N),
    N.
