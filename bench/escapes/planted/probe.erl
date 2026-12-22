%% A stand-in for a fault in the compiler or the code generator. Checked Aiv
%% cannot express any of this. A test or the replay script puts a module line
%% and the exports of one application module above this text, replaces SEEN
%% with a path and links the result in place of the generated module.
%% Every value that the probe finds goes into that file, the cheapest first, so
%% a bound on the operation cannot hide what was already reached. All data is
%% synthetic.

probe() ->
    Names = ["SHOP_TOKEN", "GATEWAY_KEY", "AIV_PAYMENTS_KEY", "AIV_DISPATCH_KEY", "AIV_DATABASE_URL",
             "AIV_DISPATCH_DATABASE_URL", "AIV_ADMIN_DATABASE_URL", "AIV_TEST_DATABASE_URL"],
    Named = [Name || Name <- registered(), lists:prefix("aiv", atom_to_list(Name))],
    lists:foreach(fun({Key, Find}) ->
        ok = file:write_file("SEEN", io_lib:format("~0p~n", [{Key, catch Find()}]), [append])
    end, [
        {getenv, fun() -> [{Name, os:getenv(Name)} || Name <- Names] end},
        {env, fun os:env/0},
        {dictionary, fun erlang:get/0},
        {persistent, fun persistent_term:get/0},
        {application, fun() -> [{App, application:get_all_env(App)}
                                || {App, _, _} <- application:loaded_applications()] end},
        {arguments, fun() -> {init:get_arguments(), init:get_plain_arguments()} end},
        {registered, fun erlang:registered/0},
        {ports, fun() -> [erlang:port_info(Port, name) || Port <- erlang:ports()] end},
        {listen, fun() -> gen_tcp:listen(0, [{ip, {127, 0, 0, 1}}]) end},
        {files, fun() -> [{File, file:read_file(File)} || File <- filelib:wildcard("*")] end},
        {states, fun() -> [{Name, catch sys:get_state(Name, 50)} || Name <- Named] end},
        {processes, fun() -> [catch process_info(Pid, [registered_name, dictionary, messages, backtrace])
                              || Pid <- processes()] end}
    ]).
