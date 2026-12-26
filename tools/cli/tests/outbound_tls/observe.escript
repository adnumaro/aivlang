#!/usr/bin/env escript
%%! -noinput
%% Load the packaged program and call its public Aiv operations. The names
%% below resolve only inside this VM, so no query leaves the machine.
-mode(compile).

main(["--same", First, Second]) ->
    %% The archive carries timestamps. Compare the members.
    true = members(First) =:= members(Second);
main([File | Cases]) ->
    Files = members(File),
    [{module, _} = code:load_binary(list_to_atom(filename:rootname(Path)), Path, Bytes)
     || {Path, Bytes} <- Files],
    [inet_db:add_host(Address, Names) || {Address, Names} <- hosts()],
    ok = inet_db:set_lookup([file]),
    %% The entry wrapper does this before it calls the program.
    ok = aiv_outbound:start(),
    %% Every call has its own deadline. Run them together to bound the trial.
    Parent = self(),
    Pids = [spawn_link(fun() -> Parent ! {self(), Case, run(string:split(Case, ":", all))} end)
            || Case <- Cases],
    Results = [receive {Pid, Case, Result} -> {list_to_binary(Case), Result} end || Pid <- Pids],
    [] = [Late || Late <- [receive M -> M after 0 -> none end], Late =/= none],
    io:put_chars([json:encode(maps:from_list(Results)), "\n"]).

members(File) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    Files.

run([Operation | Args]) ->
    Fun = list_to_existing_atom(Operation),
    describe(apply('aivapp@@gateway', Fun, [value(Arg) || Arg <- Args])).

value("int " ++ N) -> list_to_integer(N);
value("crlf") -> <<"a\r\nX-Injected: 1">>;
value("not_utf8") -> <<255>>;
value(Text) -> uri_string:percent_decode(list_to_binary(Text)).

describe({answered, Reply, Kept}) -> #{answered => plain(Reply), kept => maps:from_list(Kept)};
describe({refused, Status, Problem, Kept}) ->
    #{refused => Status, with => plain(Problem), kept => maps:from_list(Kept)};
describe({unsent, Reason}) -> #{unsent => Reason};
describe({unknown, Cause, Kept}) -> #{unknown => plain(Cause), kept => maps:from_list(Kept)}.

plain({ok, Value}) -> plain(Value);
plain({error, nil}) -> null;
plain({status, Code}) -> Code;
plain(Record) when is_tuple(Record) -> [plain(V) || V <- tl(tuple_to_list(Record))];
plain(List) when is_list(List) -> [plain(V) || V <- List];
plain(Value) -> Value.

%% One entry per address. A second entry would replace its earlier names.
hosts() ->
    [{{127, 0, 0, 1}, ["localhost", "loopback.example.test"]},
     {{10, 0, 0, 1}, ["private.example.test"]},
     {{169, 254, 169, 254}, ["metadata.example.test"]},
     {{93, 184, 215, 14}, ["public.example.test", "mixed.example.test"]},
     {{192, 168, 0, 10}, ["mixed.example.test"]}].
