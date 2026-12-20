%% PostgreSQL extended query protocol for the single-primary ledger.
%% Only generated statements reach Parse. Values travel in Bind, never in SQL.
%% The caller must discard this connection on every failure, including when
%% the peer disconnects before acknowledging COMMIT. Never expose ErrorResponse.
aiv_pg_query(Conn, Sql, Params) ->
    try
        true = is_binary(Sql) andalso byte_size(Sql) > 0 andalso byte_size(Sql) =< 1048576,
        nomatch = binary:match(Sql, <<0>>),
        Count = length(Params),
        true = Count =< 32,
        %% Infer parameter types in the actual statement context. Describe
        %% the unnamed statement before choosing any binary encodings.
        ok = aiv_pg_send(Conn, [
            aiv_pg_query_msg($P, [0, Sql, <<0,0:16>>]),
            aiv_pg_query_msg($D, <<$S,0>>),
            aiv_pg_query_msg($H, <<>>)
        ]),
        {$1, <<>>} = aiv_pg_query_recv(Conn),
        {$t, <<Count:16, Types/binary>>} = aiv_pg_query_recv(Conn),
        Arguments = aiv_pg_query_args(Types, Params),
        Columns = case aiv_pg_query_recv(Conn) of
            {$n, <<>>} -> [];
            {$T, <<N:16, Description/binary>>} when N =< 32 ->
                aiv_pg_query_columns(N, Description)
        end,
        %% One binary format code applies to all parameters, another to
        %% every result column. Execute the unnamed portal once, then Sync.
        ok = aiv_pg_send(Conn, [
            aiv_pg_query_msg($B, [<<0,0,1:16,1:16,Count:16>>, Arguments, <<1:16,1:16>>]),
            aiv_pg_query_msg($E, <<0,0:32>>),
            aiv_pg_query_msg($S, <<>>)
        ]),
        {$2, <<>>} = aiv_pg_query_recv(Conn),
        aiv_pg_query_rows(Conn, Sql, Columns, [], 0)
    catch _:_ -> error(aiv_pg_query_failed) end.

aiv_pg_query_msg(Tag, Body) ->
    Size = iolist_size(Body) + 4,
    true = Size =< 3145728,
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

%% Only the built-in scalar types used by the ledger, its lock calls and
%% the catalog audit. Never create an atom from a returned column name.
aiv_pg_query_type(16) -> bool;
aiv_pg_query_type(17) -> bytea;
aiv_pg_query_type(19) -> text; % pg_catalog.name
aiv_pg_query_type(20) -> int8;
aiv_pg_query_type(21) -> int2;
aiv_pg_query_type(23) -> int4;
aiv_pg_query_type(25) -> text;
aiv_pg_query_type(2278) -> void.

aiv_pg_query_args(<<>>, []) -> [];
aiv_pg_query_args(<<Oid:32, Rest/binary>>, [Arg|More]) ->
    Type = aiv_pg_query_type(Oid),
    Field = case Arg of
        nil -> <<-1:32/signed>>;
        _ ->
            Data = aiv_pg_query_encode(Type, Arg),
            true = byte_size(Data) =< 1048604,
            [<<(byte_size(Data)):32>>, Data]
    end,
    [Field | aiv_pg_query_args(Rest, More)].

aiv_pg_query_encode(bool, false) -> <<0>>;
aiv_pg_query_encode(bool, true) -> <<1>>;
aiv_pg_query_encode(int2, V) -> aiv_pg_query_int(V, 16);
aiv_pg_query_encode(int4, V) -> aiv_pg_query_int(V, 32);
aiv_pg_query_encode(int8, V) -> aiv_pg_query_int(V, 64);
aiv_pg_query_encode(bytea, V) when is_binary(V) -> V;
aiv_pg_query_encode(text, V) -> aiv_pg_query_text(V).

%% Bit syntax alone would silently truncate an out-of-range parameter.
aiv_pg_query_int(V, Bits) when is_integer(V) ->
    Bytes = <<V:Bits/signed>>,
    <<V:Bits/signed>> = Bytes,
    Bytes.

aiv_pg_query_text(V) when is_binary(V) ->
    nomatch = binary:match(V, <<0>>),
    V = unicode:characters_to_binary(V),
    V.

%% Statement Describe always reports format 0. Bind selects format 1.
aiv_pg_query_columns(0, <<>>) -> [];
aiv_pg_query_columns(N, Description) when N > 0 ->
    [Name, <<_:32,_:16,Oid:32,_:16,_:32,0:16,Rest/binary>>] =
        binary:split(Description, <<0>>),
    true = byte_size(Name) =< 63,
    [aiv_pg_query_type(Oid) | aiv_pg_query_columns(N - 1, Rest)].

%% The history cursor fetches 16 frames at a time. Other calls return
%% at most one row. The socket layer bounds the length before allocation.
aiv_pg_query_rows(Conn, Sql, Columns, Rows, N) ->
    case aiv_pg_query_recv(Conn) of
        {$D, <<Fields:16, Data/binary>>} when Fields > 0, Fields =:= length(Columns),
                N < 16, byte_size(Data) =< 3145728 ->
            Row = aiv_pg_query_row(Columns, Data),
            aiv_pg_query_rows(Conn, Sql, Columns, [Row|Rows], N + 1);
        {$C, Tag} when byte_size(Tag) =< 64 ->
            {$Z, <<State>>} = aiv_pg_query_recv(Conn),
            true = State =:= $I orelse State =:= $T,
            Count = aiv_pg_query_count(Sql, Tag, State, N),
            #{rows => lists:reverse(Rows), num_rows => Count}
    end.

aiv_pg_query_row([], <<>>) -> [];
aiv_pg_query_row([_|Types], <<-1:32/signed, More/binary>>) ->
    [nil | aiv_pg_query_row(Types, More)];
aiv_pg_query_row([Type|Types], <<Size:32, Field:Size/binary, More/binary>>) when Size =< 1048604 ->
    [aiv_pg_query_decode(Type, Field) | aiv_pg_query_row(Types, More)].

aiv_pg_query_decode(bool, <<0>>) -> false;
aiv_pg_query_decode(bool, <<1>>) -> true;
aiv_pg_query_decode(int2, <<V:16/signed>>) -> V;
aiv_pg_query_decode(int4, <<V:32/signed>>) -> V;
aiv_pg_query_decode(int8, <<V:64/signed>>) -> V;
aiv_pg_query_decode(bytea, V) -> V;
aiv_pg_query_decode(text, V) -> aiv_pg_query_text(V);
aiv_pg_query_decode(void, <<>>) -> nil.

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
        <<"SET",0>> when N =:= 0 -> 0;
        <<"LOCK TABLE",0>> when N =:= 0 -> 0;
        <<"DECLARE CURSOR",0>> when N =:= 0 -> 0;
        <<"CLOSE CURSOR",0>> when N =:= 0 -> 0
    end.

aiv_pg_query_number(Count) ->
    [Value, <<>>] = binary:split(Count, <<0>>),
    N = binary_to_integer(Value),
    true = N >= 0 andalso N < 1 bsl 63,
    Value = integer_to_binary(N),
    N.
