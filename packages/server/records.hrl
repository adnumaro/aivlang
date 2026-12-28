%% A request locks exactly one parent, using the same advisory key as a
%% replacement. Keep that lock and the active grant through the final INSERT.
%% Only the HTTP parser can construct a record_op tuple.
rec_root(<<"r:",_/binary>>) -> throw(aiv_denied);
rec_root(_) -> ok.

rec_set_clock() ->
    case {rec_test_clock(),os:getenv("AIV_TEST_RECORD_TIME")} of
        {false,false} -> ok;
        {true,Text} when is_list(Text) ->
            N = list_to_integer(Text),
            Text = integer_to_list(N),
            true = N >= 0 andalso N =< 253402300799,
            true = os:unsetenv("AIV_TEST_RECORD_TIME"),
            persistent_term:put({?MODULE,test_time}, N)
    end.

rec_now() ->
    case persistent_term:get({?MODULE,test_time}, real) of
        real -> {erlang:system_time(second),false};
        Fixed -> {Fixed,true}
    end.

rec_route(Project,[Family|Tail]=Rest) ->
    case Family =:= rec_family() of
        false -> web_resource(Project,Rest);
        true ->
            case Tail of
                [] -> {record_op,Project,{create,<<"create">>}};
                [Name] ->
                    case rec_updatable(Name) of
                        true -> {record_op,Project,{batch,Name}};
                        false -> {record_op,Project,{read,rec_id(Name)}}
                    end;
                [Key,Op] ->
                    true = rec_updatable(Op),
                    {record_op,Project,{edit,rec_id(Key),Op}};
                _ -> missing
            end
    end;
rec_route(Project,[]) -> web_resource(Project,[]).

rec_id(Key) when is_binary(Key), byte_size(Key) =< 39 ->
    N = binary_to_integer(Key),
    true = N > 0 andalso N < (1 bsl 128),
    Key = integer_to_binary(N).

rec_http({Project,{read,Key},'GET'},Headers,_,Call) ->
    <<"0">> = maps:get(<<"content-length">>,Headers,<<"0">>),
    Call({record_op,Project,{read,Key}});
rec_http({_,{read,_},_},_,_,_) -> {{405,<<"GET">>},#{<<"error">> => <<"method">>}};
rec_http({Project,Route,'POST'},_,Body,Call) ->
    #{<<"id">> := Id} = Input = Body(),
    match = identifier(Id),
    {Op,Mode,Items} = rec_parse(Route,maps:remove(<<"id">>,Input)),
    true = length(Items) > 0 andalso length(Items) =< 512,
    Call({record_op,Project,{write,Id,Op,Mode,Items}});
rec_http(_,_,_,_) -> {{405,<<"POST">>},#{<<"error">> => <<"method">>}}.

rec_parse({create,Op},#{<<"input">> := I}=M) when map_size(M)=:=1, is_map(I) ->
    {Op,one,[I]};
rec_parse({create,Op},#{<<"items">> := Items}=M) when map_size(M)=:=1, is_list(Items) ->
    true = lists:all(fun is_map/1,Items),
    {Op,many,Items};
rec_parse({edit,Key,Op},#{<<"version">> := _,<<"input">> := _}=Item) when map_size(Item)=:=2 ->
    {Op,one,[rec_edit(Item#{<<"key">> => Key})]};
rec_parse({batch,Op},#{<<"items">> := Items}=M) when map_size(M)=:=1, is_list(Items) ->
    Keys = [maps:get(<<"key">>,I) || I <- Items],
    true = length(lists:usort(Keys)) =:= length(Items),
    {Op,many,[rec_edit(I) || I <- Items]}.

rec_edit(#{<<"version">> := V,<<"key">> := Key,<<"input">> := In}=Item)
        when map_size(Item)=:=3, is_map(In), is_integer(V), V > 0, V < 9223372036854775807 ->
    Key = rec_id(Key),
    Item.

rec_input({record_op,Project,Intent}) ->
    fun(Directory,Ns,Digest,Live) ->
        rec_root(Project),
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Project,Live),
        gate_require(Role =:= owner orelse Role =:= rec_role()),
        rec_execute(Project,Actor,Intent,Live)
    end;
rec_input(Input) -> gate_action(Input).

%% This prefix is reserved in this profile, including the authenticated pipe.
%% PostgreSQL sees only the ledger's keyed indexes and sealed frames. Every
%% stored record is found by its key, so nothing about this ever changes.
rec_key(Parts) ->
    Hash = binary:encode_hex(crypto:hash(sha256,seal_bound(seal_form(Parts))),lowercase),
    <<"r:", Hash/binary>>.

rec_store(Key,Id,V,Value,Actor,Live) ->
    persist(#{<<"id">> => Id, <<"key">> => Key, <<"actor">> => Actor,
                   <<"version">> => V, <<"value">> => Value},Live).

%% Bind additions to the entire namespace at the same commit as the grants.
%% Even projects not yet opened by a new worker retain their default values.
rec_additions() ->
    {record,_,_,Fields} = rec_schema(),
    maps:map(fun(Name,Default) ->
        {Name,Type} = lists:keyfind(Name,1,Fields),
        rec_key({Type,Default})
    end,rec_defaults()).

-ifdef(REC_UNITS).
rec_units() -> ?REC_UNITS.
-else.
rec_units() -> <<>>.
-endif.

%% Count allocates positions. Only a weighted namespace stores a distinct
%% charge. A missing charge on an existing weighted head is never zero.
rec_balance({0,_}) -> {0,0,0};
rec_balance({V,#{<<"count">> := Count}=Meta}) when is_integer(Count), Count >= 0 ->
    Used = case rec_units() of
        <<>> -> Count;
        _ -> maps:get(<<"used">>,Meta)
    end,
    true = is_integer(Used) andalso Used >= 0,
    {V,Count,Used}.

rec_parent(#{<<"key">> := Project, <<"value">> := Parent},Live) ->
    {_,_,Used} = rec_balance(row(rec_key({head,Project}),Live)),
    rec_quota(Parent,Used).

rec_quota(Parent,Used) ->
    case rec_capacity() of
        <<>> -> gate_require(rec_units() =:= <<>>);
        Field ->
            Max = maps:get(Field,Parent),
            gate_require(is_integer(Max) andalso Used >= 0 andalso Max >= Used)
    end.

rec_weight(Field,Value) ->
    Weight = maps:get(Field,Value),
    gate_require(is_integer(Weight) andalso Weight >= 0 andalso Weight =< 9223372036854775807),
    Weight.

rec_upgrade(Old) ->
    Row = maps:merge(rec_defaults(),Old),
    _ = decode_record(rec_schema(),Row),
    Row.

rec_item(Project,Key,Live) ->
    Physical = rec_key({child,Project,Key}),
    {V,Row} = row(Physical,Live),
    {Physical,V,Row}.

rec_execute(Project,_,{read,Key},Live) ->
    case rec_item(Project,Key,Live) of
        {_,0,_} -> {#{<<"error">> => <<"missing">>},missing};
        {_,V,#{<<"value">> := Value}=Row} ->
            Public = maps:with([<<"created">>,<<"position">>],Row),
            {Public#{<<"key">> => Key,<<"version">> => V,
                     <<"value">> => rec_upgrade(Value)},read}
    end;
rec_execute(Project,Actor,{write,Id,Op,Mode,Items},Live) ->
    Request = rec_key({request,Actor,Id}),
    Intent = #{<<"op">> => Op,<<"batch">> => Mode =:= many,<<"items">> => Items},
    %% Root writes share the request namespace. Only the receipt row
    %% can answer a child retry, regardless of the shape of the parent.
    Receipt = rec_key({receipt,Request}),
    case prior(Request,Project,Live) of
        #{<<"key">> := Receipt,<<"version">> := 0,<<"actor">> := Actor,
          <<"value">> := #{<<"intent">> := Intent,<<"reply">> := Reply}} ->
            {Reply,replay};
        none ->
            rec_write(Project,Actor,Id,Request,Intent,Live);
        _ -> throw(aiv_sent)
    end.

%% The entire command remains one transaction. Fetch at most eight prior
%% children at a time, even if a small input refers to very large values.
rec_plan(Project,Op,Item) ->
    Key = case Op of
        <<"create">> ->
            <<Random:128>> = crypto:strong_rand_bytes(16),
            rec_id(integer_to_binary(Random));
        _ -> maps:get(<<"key">>,Item)
    end,
    {rec_key({child,Project,Key}),Key,Item}.

rec_window(Plans) -> [P || {P,_,_} <- lists:sublist(Plans,8)].

rec_fold([],[],_,_,State,Acc) -> {lists:reverse(Acc),State};
rec_fold(Plans,[],Live,Apply,State,Acc) ->
    Rows = pg_record_rows(rec_window(Plans),Live),
    rec_fold(Plans,Rows,Live,Apply,State,Acc);
rec_fold([Plan|Tail],[Row|Rows],Live,Apply,State,Acc) ->
    {Result,Next} = Apply(Plan,pg_record_value(Row,Live),State),
    rec_fold(Tail,Rows,Live,Apply,Next,[Result|Acc]).

rec_write(Project,Actor,Id,Request,#{<<"op">> := Op,<<"items">> := Items,
                                    <<"batch">> := Batch}=Intent,Live) ->
    Plans = [rec_plan(Project,Op,Item) || Item <- Items],
    %% Include generated IDs in the distinctness check before reading ahead.
    true = length(lists:usort([P || {P,_,_} <- Plans])) =:= length(Items),
    Keys = [Project,rec_key({head,Project})|rec_window(Plans)],
    [Root,Head|Rows] = pg_record_rows(Keys,Live),
    {PV,Parent} = pg_record_value(Root,Live),
    gate_require(PV > 0),
    {V,Count,Used} = rec_balance(pg_record_value(Head,Live)),
    NewCount = case Op of <<"create">> -> Count+length(Items); _ -> Count end,
    Initial = case rec_units() of
        <<>> -> rec_quota(Parent,NewCount), NewCount;
        _ -> Used
    end,
    {Now,Test} = rec_now(),
    Evidence = #{<<"now">> => Now, <<"rule">> => rec_rule(), <<"test">> => Test,
                 <<"project_version">> => PV},
    %% The parent lock covers the whole batch. A later item can release
    %% units needed by an earlier one, so check only the final balance.
    Apply = fun(Plan,Row,{I,Total}) ->
        {Result,Delta} = rec_change(Plan,Row,Actor,Op,Parent,Count+I,Request,I,Evidence,Live),
        {Result,{I+1,Total+Delta}}
    end,
    {Results,{_,NewUsed}} = rec_fold(Plans,Rows,Live,Apply,{1,Initial},[]),
    Header = case rec_units() of
        <<>> -> #{<<"count">> => NewCount};
        _ ->
            rec_quota(Parent,NewUsed),
            #{<<"count">> => NewCount,<<"used">> => NewUsed}
    end,
    case NewCount =/= Count orelse NewUsed =/= Used of
        true ->
            rec_store(rec_key({head,Project}),rec_key({advance,Request}),V,Header,Actor,Live);
        false -> ok
    end,
    Output = case Batch of true -> #{<<"items">> => Results}; false -> hd(Results) end,
    Reply = Output#{<<"id">> => Id,<<"commit">> => true},
    Decision = Evidence#{<<"intent">> => Intent,<<"reply">> => Reply},
    rec_store(rec_key({receipt,Request}),Request,0,Decision,Actor,Live),
    {Reply,commit}.

rec_change({Physical,Key,Item},{V,Record},Actor,Op,Parent,Next,Request,I,
           #{<<"now">> := Now}=Evidence,Live) ->
    {Created,Position,Author,Old,Input} = case Op of
        <<"create">> ->
            0 = V,
            {Now,Next,Actor,#{},Item};
        _ ->
            #{<<"key">> := Key,<<"version">> := Base,<<"input">> := Body} = Item,
            gate_require(V =:= Base),
            #{<<"value">> := Previous,<<"created">> := At,<<"position">> := Pos,
              <<"author">> := Origin} = Record,
            {At,Pos,Origin,rec_upgrade(Previous),Body}
    end,
    Public = #{<<"key">> => Key,<<"created">> => Created,<<"position">> => Position},
    Context = Public#{<<"actor">> => Actor,<<"author">> => Author,<<"now">> => Now},
    Value = rec_decide(Op,Context,Parent,Old,Input),
    %% Charge the approved output, never a caller-supplied estimate.
    Delta = case rec_units() of
        <<>> -> 0;
        Field when V =:= 0 -> rec_weight(Field,Value);
        Field -> rec_weight(Field,Value) - rec_weight(Field,Old)
    end,
    Stored = maps:merge(Evidence,Public#{<<"author">> => Author,<<"value">> => Value,
                                        <<"request">> => Request}),
    rec_store(Physical,rec_key({item,Request,I}),V,Stored,Actor,Live),
    {Public#{<<"version">> => V+1},Delta}.

%% Evaluate only pure Aiv code in a bounded worker, never in the connection
%% owner. Failure at any item aborts the same PostgreSQL transaction.
rec_decide(Op,Context,Parent,Old,Input) ->
    {Pid,Ref} = spawn_opt(fun() ->
        process_flag(sensitive,true),
        %% The next operation has to be able to read what this one stores.
        Result = try
                     Value = rec_apply(Op,Context,Parent,Old,Input),
                     _ = decode_record(rec_schema(),Value),
                     {ok,Value}
                 catch throw:aiv_rejected -> rejected;
                       throw:bad_record -> invalid;
                       _:_ -> failed end,
        exit({record_vote,Result})
    end,[monitor,{max_heap_size,#{size=>4000000,kill=>true,error_logger=>false}}]),
    receive
        {'DOWN',Ref,process,Pid,{record_vote,{ok,Value}}} -> Value;
        {'DOWN',Ref,process,Pid,{record_vote,rejected}} -> throw(aiv_rejected);
        {'DOWN',Ref,process,Pid,{record_vote,invalid}} -> throw(aiv_invalid);
        {'DOWN',Ref,process,Pid,_} -> error(record_vote_failed)
    after 1000 ->
        exit(Pid,kill),
        demonitor(Ref,[flush]),
        error(record_vote_timeout)
    end.

%% Same contract lock order as deployment, key changes and directory disable.
%% Source and directory fingerprints stay inside the deployment process.
rec_activate(Name,Epoch) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Expected = list_to_integer(Epoch),
        true = Expected >= 0 andalso Expected < 9223372036854775807,
        Given = activation_given(),
        {Digest,_,Records} = gate_directory(gate_source(),Ns),
        gate_validate(Records),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok,Next} = pg_transaction(Pool,fun(Conn) ->
            pg_query(Conn,<<"SET TRANSACTION ISOLATION LEVEL READ COMMITTED">>,[]),
            pg_query(Conn,<<"SET LOCAL lock_timeout = '5s'">>,[]),
            pg_query(Conn,<<"SELECT pg_catalog.pg_advisory_xact_lock(1095325200, pg_catalog.hashtext($1))">>,[Ns]),
            pg_query(Conn,<<"LOCK TABLE ONLY ",Schema/binary,".contract IN ACCESS EXCLUSIVE MODE">>,[]),
            pg_audit(Conn,Ns),
            {_,Seal} = pg_storage(Conn,Ns),
            Admin = pg_contract(Conn,Schema,Seal,<<"read committed">>),
            {_,Service} = aiv_storage(),
            true = Admin =/= Service,
            %% The shape check and any new sealed descriptor roll back along
            %% with this update if a prior field has changed or disappeared.
            #{rows := [[Seq]]} = pg_query(Conn, <<
                "UPDATE ONLY ",Schema/binary,".contract SET grant_epoch=grant_epoch+1, grant_digest=$1 "
                "WHERE singleton AND grant_epoch=$2 RETURNING grant_epoch"
            >>, [Digest,Expected]),
            activation_store(Conn,Schema,Seal,Seq,Given#{<<"digest">> => Digest}),
            Live = {postgres,Conn,{Schema,Seal}},
            Identity = rec_key(schema),
            {Version,Old} = row(Identity,Live),
            Added = rec_additions(),
            Old = maps:with(maps:keys(Old),Added),
            case Old =:= Added of
                true -> ok;
                false ->
                    rec_store(Identity,rec_key({schema,Seq}),Version,Added,rec_rule(),Live)
            end,
            Seq
        end,[{timeout,15000}]),
        json:encode(#{ok => true,namespace => Ns,epoch => Next,enabled => true})
    end).
