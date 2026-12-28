%% The entry of `aivk judge` has this. Each page is computed in a process of its own, with the
%% time and the memory that a view has in the service (packages/http/pages.hrl). Here every part
%% also says where the source builds it, and a table then takes 1.6 times the memory. What
%% became of a page is a line of the file `pages`: its state, its kind and its address or its
%% equation.
-define(JUDGE_TIME, 1000).
-define(JUDGE_HEAP, 6400000).

%% Each page of a site goes into a file with its number. Pure has the pages whose view does
%% nothing else, and nothing asks for the others.
site(Addresses, Values, Pure, View) ->
    Read = [Page || Address <- Addresses, {ok, Page} <- ['aiv@pages':read(Address)]],
    Tag = fun(Page) when is_atom(Page) -> Page; (Page) -> element(1, Page) end,
    Pages = lists:usort([begin {url, Address} = 'aiv@pages':address(Page), {Address, Page} end || Page <- Read ++ Values]),
    Write = fun({Address, Page}, At) ->
        Text = case lists:member(Tag(Page), Pure) of true -> judged(fun() -> View(Page) end); false -> acts end,
        {What, Next} = case Text of
            {failed, _, _} -> {Text, At};
            _ when is_atom(Text) -> {Text, At};
            _ -> judged_write(integer_to_list(At), Text), {page, At + 1}
        end,
        {judged_line(What, atom_to_binary(Tag(Page)), Address), Next}
    end,
    {Lines, _} = lists:mapfoldl(Write, 0, Pages),
    judged_told(Lines).

%% A page without an address, or the one of an equation.
alone(File, Name, Page) ->
    judged_told(case judged(Page) of
        {failed, _, _} = Failed -> judged_line(Failed, <<>>, Name);
        Text -> judged_write(File, Text), []
    end).

%% A case: its page, and the line that a person does not hear there.
cased(File, Name, Case) ->
    judged_told(case judged(Case) of
        {failed, _, _} = Failed -> judged_line(Failed, <<>>, Name);
        Own ->
            judged_write(File, 'aiv@html':render('aiv@html':page_of(Own))),
            Missing = [lists:join(0, [Why, Line, Around | Heard]) || {Why, Line, Around, Heard} <- 'aiv@html':missing(Own)],
            ok = file:write_file(File ++ ".missing", Missing), []
    end).

%% The text of a page, and what aiv/html reads in it: its lines and its parts.
judged_write(File, Text) ->
    ok = file:write_file(File ++ ".html", Text),
    case 'aiv@html':read(Text) of
        {ok, {Lines, Parts}} -> ok = file:write_file(File ++ ".parts", [Lines, 0, Parts]);
        {error, nil} -> ok
    end.

judged_told(Lines) -> ok = file:write_file("pages", Lines, [append]).

judged_line({failed, Why, Place}, Kind, Address) -> [<<"failed">>, $\t, Kind, $\t, Address, $\t, atom_to_binary(Why), $\t, Place, $\n];
judged_line(What, Kind, Address) -> [atom_to_binary(What), $\t, Kind, $\t, Address, $\n].

judged(Page) ->
    {Pid, Ref} = spawn_opt(fun() ->
        exit({page, try Page()
            %% The program has said which value it is.
            catch error:{needs_itself, _} -> halt(1);
                  _:_:Stack -> {failed, error, iolist_to_binary(place(Stack))} end})
    end, [monitor, {max_heap_size, #{size => ?JUDGE_HEAP, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {page, Result}} -> Result;
        {'DOWN', Ref, process, Pid, _} -> {failed, memory, <<>>}
    after ?JUDGE_TIME -> exit(Pid, kill), demonitor(Ref, [flush]), {failed, time, <<>>}
    end.
