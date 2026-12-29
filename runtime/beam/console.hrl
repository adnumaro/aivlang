%% The entry of a console program and of a worker has this. If nobody reads the output any
%% more, the program ends like every other tool in a pipe, with 141. Only OTP's report of
%% the closed output says why a write failed, so end the program there. A service does not
%% have it, because it goes on without a reader.
console() ->
    logger:add_primary_filter(aiv_output, {fun closed/2, nil}).

closed(#{msg := {"Writer crashed (~p)", [epipe]}, meta := #{mfa := {user_drv, _, _}}}, _) ->
    halt(141);
closed(#{msg := {"Writer crashed (~p)", [Why]}, meta := #{mfa := {user_drv, _, _}}}, _) ->
    try io:put_chars(standard_error, io_lib:format("The output could not be written: ~0p\n", [Why]))
    catch _:_ -> ok end,
    halt(1);
closed(_, _) -> ignore.
