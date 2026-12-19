%% Only the host holds the requested write. A vote cannot replace it.
invoke(#{<<"intent">> := Intent, <<"state">> := State} = Input) when map_size(Input) =:= 2 ->
    case '$entry':main(Intent, State) of
        commit -> #{<<"commit">> => true};
        {reject, Reason} -> #{<<"reject">> => Reason}
    end.
