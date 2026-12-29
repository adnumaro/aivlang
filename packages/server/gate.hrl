%% What every guarded service does with a request, whether its people stand in a file of the
%% operator (access.hrl) or are rows of the database (people.hrl).
%% Only an explicit policy decision may produce a denial in private traces.
%% Runtime failures still receive the same opaque response on the wire.
gate_require(true) -> ok;
gate_require(false) -> throw(aiv_denied).

%% Somebody else was faster.
gate_fresh(true) -> ok;
gate_fresh(false) -> throw(aiv_changed).

%% The same request was done before, with these values or with others.
gate_again(true) -> ok;
gate_again(false) -> throw(aiv_sent).

gate_lookup(Key,Map) ->
    case maps:find(Key,Map) of
        {ok,Value} -> Value;
        error -> throw(aiv_denied)
    end.

%% A person in one record, for the program: the same one each time there, and another one in any
%% other record. Whoever sees it finds nobody without the key. That key never changes, so the
%% author of an old version is still the same one after another root and after a leak. `Person` is
%% the name in the file of the operator, or 16 random bytes that a row of the database keeps.
gate_ref(Seal,Ns,Record,Person) -> gate_named(Seal,[<<"actor">>,Ns,Record,Person]).

%% What refers to a person comes from this key.
gate_named(#{refers := Key},Parts) -> binary:encode_hex(seal_mac(Key,Parts),lowercase).

%% ---- the number of a version ----

%% Whoever reads a record gets a number with it, and sends that number with a change. It counts the
%% changes that this reader could see, so it tells nobody that something hidden has changed. The head
%% of a version has these counts in `seen`: for everybody without a role, for members, for editors and
%% for the owner. How many versions there really are PostgreSQL knows, and nobody who asks.
%%
%% The owner sees every value. So without a count for them there is no version. Whoever gets a record
%% that has no count for them, since another form or since a record around it is public, has the first
%% version.
gate_number(_, [_, _, _, 0]) -> 0;
gate_number(Role, [Public, Member, Editor, Owner]) ->
    max(1, case Role of owner -> Owner; editor -> Editor; member -> Member; _ -> Public end).

%% The counts of the next version. Both functions say what the host gives of a version to a role, or
%% none.
gate_counted(Seen, Before, After) ->
    lists:zipwith(fun(Role, Count) ->
        case {Before(Role), After(Role)} of
            {Same, Same} -> Count;
            {none, _} -> Count + 1;
            _ -> max(1, Count) + 1
        end
    end, [denied, member, editor, owner], Seen).

gate_voted(Outcome) ->
    case Outcome of
        commit -> ok;
        invalid_record -> throw(aiv_invalid);
        {reject,Why} -> throw({aiv_rejected,Why});
        failed -> error(vote_failed)
    end.

gate_packet({http,<<"Bearer ",Token/binary>>,Bytes}) -> {Token,Bytes};
gate_packet(<<Token:64/binary," ",Bytes/binary>>) -> {Token,Bytes}.

%% Somebody without a token is a visitor, and gets an answer only where a page would show them
%% something: gate_visits/1 says for which questions. A token that nobody has is refused. The
%% digest of the token stands for the person from here on.
gate_input({http,<<>>,Intent}) ->
    try gate_visits(Intent) of
        true -> {none,?ACTION(Intent)};
        false -> throw(aiv_invalid)
    catch error:_ -> throw(aiv_invalid) end;
gate_input(Input) ->
    try
        {Token,Payload} = gate_packet(Input),
        hex(Token),
        {binary:encode_hex(crypto:hash(sha256,Token),lowercase),?ACTION(Payload)}
    catch error:_ -> throw(aiv_invalid) end.

gate_transact(Input, State) ->
    try
        {Digest,Action} = gate_input(Input),
        {Result,Outcome} = gate_authorized(Digest, Action, State),
        Status = case Outcome of conflict -> 409; capacity -> 503; missing -> 404; _ -> 200 end,
        {Status,Result,State,Outcome}
    catch
        throw:aiv_invalid -> gate_refusal(State,invalid);
        %% The caller may see the list. Only its place in it is unknown.
        throw:aiv_position -> {400,#{<<"error">> => <<"position">>},State,invalid};
        throw:Why when Why =:= aiv_denied; Why =:= aiv_changed; Why =:= aiv_sent -> gate_refusal(State,denied);
        %% The words of the rule are for the program and not for whoever asks.
        throw:Why when Why =:= aiv_rejected; element(1,Why) =:= aiv_rejected -> gate_refusal(State,reject);
        throw:aiv_stale_directory -> gate_refusal(State,stale_directory);
        throw:{aiv_many,Event} -> gate_told(Event), gate_refusal(State,too_many);
        _:_ -> gate_refusal(State,unavailable)
    end.

gate_refusal(State,Outcome) -> {403,#{<<"error">> => <<"denied">>},State,Outcome}.
