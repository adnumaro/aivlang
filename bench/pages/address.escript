#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).
%% How long both directions of an address take, for programs with more and more kinds of pages
%% whose paths have the same number of parts. The page is the last one that a reader tries.
%%
%%   escript bench/pages/address.escript
main(_) ->
    Root = filename:dirname(filename:dirname(filename:dirname(filename:absname(escript:script_name())))),
    {ok, Kit} = file:read_file(filename:join(Root, "packages/core/pages.erl")),
    [begin
        Names = ["page_" ++ integer_to_list(I) || I <- lists:seq(1, Kinds)],
        Plan = [[io_lib:format("page(~s) -> {[<<\"section\">>,<<\"~s\">>,{2,string,[]}],[{<<\"page\">>,3,int,1}]};~n", [Name, Name]) || Name <- Names],
            "page(_) -> error(undeclared).\nroutes(3) -> [", lists:join(",", Names), "];\nroutes(_) -> [].\nfile(Text) -> Text.\n"],
        File = "aiv@pages.erl",
        ok = file:write_file(File, [Kit, Plan]),
        {ok, Module, Beam} = compile:file(File, [binary]),
        ok = file:delete(File),
        {module, Module} = code:load_binary(Module, "", Beam),
        Page = {list_to_atom(lists:last(Names)), <<"a slug of a page">>, 2},
        {url, Address} = Module:address(Page),
        {ok, Page} = Module:read(Address),
        Time = fun(Work) -> lists:min([element(1, timer:tc(fun() -> [Work() || _ <- lists:seq(1, 2000)] end)) || _ <- lists:seq(1, 5)]) / 2000 end,
        io:format("~b kinds: ~.2f us to write the address, ~.2f us to read it~n",
            [Kinds, Time(fun() -> Module:address(Page) end), Time(fun() -> Module:read(Address) end)]),
        true = code:delete(Module), code:purge(Module)
    end || Kinds <- [10, 100, 1000]].
