%% The entry of `aivk judge` has this. It writes the text of each page of a site into a file
%% with its number, and what became of each page into `pages`. Pure has the pages whose view
%% does nothing else, and nothing asks for the others.
site(Addresses, Values, Pure, View) ->
    Read = [Page || Address <- Addresses, {ok, Page} <- ['aiv@pages':read(Address)]],
    Tag = fun(Page) when is_atom(Page) -> Page; (Page) -> element(1, Page) end,
    Pages = lists:usort([begin {url, Address} = 'aiv@pages':address(Page), {Address, Page} end || Page <- Read ++ Values]),
    Write = fun({Address, Page}, At) ->
        Text = case lists:member(Tag(Page), Pure) of true -> View(Page); false -> acts end,
        {What, Next} = case is_atom(Text) of
            true -> {Text, At};
            false -> ok = file:write_file(integer_to_list(At) ++ ".html", Text), {page, At + 1}
        end,
        {[atom_to_binary(What), $\t, atom_to_binary(Tag(Page)), $\t, Address, $\n], Next}
    end,
    {Lines, _} = lists:mapfoldl(Write, 0, Pages),
    ok = file:write_file("pages", Lines).
