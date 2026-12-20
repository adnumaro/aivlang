%% The enclosing HTTP handler owns the form, destination and hidden tokens.
%% Only trusted, checked names may cross into the form's control namespace.
ssr_html(Node, Inputs) ->
    try
        Required = ssr_ui_names(Inputs, #{save => true}),
        {Body, {Left, _, _}} = ssr_ui_node(Node, 16, {Required, 256, 131072}),
        0 = map_size(Left),
        Body
    catch _:_ -> error(bad_ssr_node) end.

ssr_ui_names([], Required) -> Required;
ssr_ui_names([Name | Rest], Required)
        when is_binary(Name), byte_size(Name) =< 64, map_size(Required) =< 64,
             not is_map_key(Name, Required) ->
    match = re:run(Name, <<"\\A[a-z][a-z0-9_]*\\z">>, [{capture, none}]),
    ssr_ui_names(Rest, Required#{Name => true}).

%% Each control consumes one permission. All branches share both budgets,
%% including empty nodes and select options. Never walk an unbounded spine.
ssr_ui_take(Key, {Required, Nodes, Bytes}) ->
    {true, Left} = maps:take(Key, Required),
    {Left, Nodes, Bytes}.

ssr_ui_step({Required, Nodes, Bytes}) when Nodes > 0 ->
    {Required, Nodes - 1, Bytes}.

ssr_ui_string(Bin, {Required, Nodes, Bytes}) when byte_size(Bin) =< Bytes ->
    {ssr_escape(Bin), {Required, Nodes, Bytes - byte_size(Bin)}}.

ssr_ui_label(Bin, State) ->
    {Safe, Next} = ssr_ui_string(Bin, State),
    false = string:trim(Bin) =:= <<>>,
    {Safe, Next}.

ssr_ui_node(Node, Depth, State) when Depth > 0 ->
    ssr_ui_render(Node, Depth, ssr_ui_step(State)).

ssr_ui_children([], _, State, Acc) -> {lists:reverse(Acc), State};
ssr_ui_children([Child | Rest], Depth, State, Acc) ->
    {Html, Next} = ssr_ui_node(Child, Depth, State),
    ssr_ui_children(Rest, Depth, Next, [Html | Acc]).

ssr_ui_render(empty, _, State) -> {[], State};
ssr_ui_render({box, <<"panel">>, Children}, Depth, State) ->
    {Body, Next} = ssr_ui_children(Children, Depth - 1, State, []),
    {[<<"<section class=\"panel\">">>, Body, <<"</section>">>], Next};
ssr_ui_render({text, Style, Value}, _, State) ->
    {Open, Close} = case Style of
        <<"eyebrow">> -> {<<"<p class=\"eyebrow\" dir=\"auto\">">>, <<"</p>">>};
        <<"heading">> -> {<<"<h1 class=\"heading\" dir=\"auto\">">>, <<"</h1>">>};
        <<"hint">> -> {<<"<p class=\"hint\" dir=\"auto\">">>, <<"</p>">>}
    end,
    {Text, Next} = ssr_ui_string(Value, State),
    {[Open, Text, Close], Next};
ssr_ui_render({field, <<"field">>, Name, Label, Value, Hint}, _, State) ->
    {Start, S1} = ssr_ui_control(Name, Label, State),
    {Safe, S2} = ssr_ui_string(Value, S1),
    {Help, Next} = ssr_ui_string(Hint, S2),
    {Description, Note} = case Hint of
        <<>> -> {[], []};
        _ -> {[<<" aria-describedby=\"ui-hint-">>, Name, <<"\"">>],
              [<<"<small id=\"ui-hint-">>, Name, <<"\" dir=\"auto\">">>, Help, <<"</small>">>]}
    end,
    %% A single-line input silently strips line breaks. Preserve multiline
    %% text in a textarea, accounting for HTML's initial newline rule.
    Control = case binary:match(Value, [<<"\n">>, <<"\r">>]) of
        nomatch -> [<<"<input type=\"text\"">>, ssr_ui_attrs(Name), Description,
                    <<" value=\"">>, Safe, <<"\">">>];
        _ -> [<<"<textarea rows=\"5\"">>, ssr_ui_attrs(Name), Description,
              <<">\n">>, Safe, <<"</textarea>">>]
    end,
    {[Start, Control, Note, <<"</div>">>], Next};
ssr_ui_render({select, <<"field">>, Name, Label, Value, Options}, _, State)
        when is_binary(Value), byte_size(Value) =< 131072 ->
    {Start, S1} = ssr_ui_control(Name, Label, State),
    {Items, Next} = ssr_ui_options(Options, Value, S1, #{}, []),
    {[Start, <<"<select">>, ssr_ui_attrs(Name), <<">">>, Items, <<"</select></div>">>], Next};
ssr_ui_render({action, <<"primary">>, Label, <<"save">>, 0, <<>>, false, []}, _, State) ->
    {Text, Next} = ssr_ui_label(Label, ssr_ui_take(save, State)),
    {[<<"<button type=\"submit\" class=\"primary\" dir=\"auto\">">>,
      Text, <<"</button>">>], Next}.

ssr_ui_control(Name, Label, State) when is_binary(Name), byte_size(Name) =< 64 ->
    {Text, Next} = ssr_ui_label(Label, ssr_ui_take(Name, State)),
    {[<<"<div class=\"field\"><label for=\"ui-field-">>, Name, <<"\" dir=\"auto\">">>,
      Text, <<"</label>">>], Next}.

ssr_ui_attrs(Name) ->
    [<<" id=\"ui-field-">>, Name, <<"\" name=\"">>, Name, <<"\" dir=\"auto\"">>].

ssr_ui_options([], Value, State, Seen, Acc) when is_map_key(Value, Seen) ->
    {lists:reverse(Acc), State};
ssr_ui_options([{option, Key, Label} | Rest], Value, State, Seen, Acc)
        when is_binary(Key), byte_size(Key) =< 131072, not is_map_key(Key, Seen) ->
    {Safe, S1} = ssr_ui_string(Key, ssr_ui_step(State)),
    nomatch = binary:match(Key, [<<"\n">>, <<"\r">>]),
    {Text, Next} = ssr_ui_label(Label, S1),
    Selected = case Key =:= Value of true -> <<" selected">>; false -> <<>> end,
    Item = [<<"<option value=\"">>, Safe, <<"\"">>, Selected, <<">">>, Text, <<"</option>">>],
    ssr_ui_options(Rest, Value, Next, Seen#{Key => true}, [Item | Acc]).

%% UTF-8 character data and quoted HTML attributes only. The caller never
%% interpolates a value into a tag name, script, stylesheet or URL.
ssr_escape(Bin) when is_binary(Bin), byte_size(Bin) =< 1048576 ->
    case unicode:characters_to_binary(Bin, utf8, utf8) of
        Bin -> ok;
        _ -> error(bad_ssr_text)
    end,
    case re:run(Bin, <<"[\\x00-\\x08\\x0B\\x0C\\x0E-\\x1F\\x7F]">>, [{capture, none}]) of
        nomatch -> ok;
        match -> error(bad_ssr_text)
    end,
    binary:replace(Bin, [<<"&">>, <<"<">>, <<">">>, <<"\"">>, <<"'">>], fun
        (<<"&">>) -> <<"&amp;">>;
        (<<"<">>) -> <<"&lt;">>;
        (<<">">>) -> <<"&gt;">>;
        (<<"\"">>) -> <<"&quot;">>;
        (<<"'">>) -> <<"&#39;">>
    end, [global]).

%% Served as a separate static stylesheet. No view data enters CSS.
ssr_css() ->
    <<"""
    :root {
      color-scheme: light;
      font: 100%/1.5 system-ui, -apple-system, "Segoe UI", sans-serif;
      color: #172f36;
      background: #f3f6f3;
      --muted: #465e65;
      --ink: #12363b;
      --accent: #006657;
      --edge: #d3dfdc;
    }
    *, *::before, *::after { box-sizing: border-box }
    body {
      margin: 0;
      min-height: 100vh;
      min-height: 100svh;
      background:
        radial-gradient(ellipse at 2% 0%, #d9eee6, transparent 48%),
        radial-gradient(ellipse at 100% 100%, #e1ecef, transparent 45%);
      overflow-wrap: anywhere;
    }
    main {
      width: min(100% - 2rem, 42rem);
      margin-inline: auto;
      padding-block: clamp(1.5rem, 7vh, 5rem) 2rem;
    }
    header, footer {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: .75rem;
      padding-inline: .25rem;
    }
    header {
      margin-bottom: 1.35rem;
      color: var(--ink);
      font-size: 1.125rem;
      font-weight: 720;
      letter-spacing: -.025em;
    }
    header::before {
      content: "";
      flex: 0 0 2.25rem;
      height: 2.25rem;
      border-radius: .7rem;
      background:
        linear-gradient(115deg, transparent 38%, #fff 39% 53%, transparent 54%) 36% 50% / 56% 55% no-repeat,
        linear-gradient(65deg, transparent 40%, #82e1be 41% 56%, transparent 57%) 71% 50% / 56% 55% no-repeat,
        var(--ink);
    }
    h1, h2, p, form { margin: 0 }
    header h1 { font: inherit }
    .panel, .login {
      position: relative;
      isolation: isolate;
      padding: clamp(1.25rem, 6vw, 3rem);
      border: 1px solid var(--edge);
      border-radius: 1.5rem;
      background: #fff;
      box-shadow: 0 1.25rem 3.5rem -1.5rem #133d3830, 0 3px 6px #133d3808;
    }
    .panel::before, .login::before {
      content: "";
      position: absolute;
      z-index: -1;
      inset: 0 0 auto auto;
      width: min(44%, 14rem);
      height: 8rem;
      border-top-right-radius: inherit;
      pointer-events: none;
      background: repeating-radial-gradient(ellipse at 110% -50%, transparent 0 9px, #deefe9 10px 11px);
      mask-image: linear-gradient(215deg, #000 8%, transparent 68%);
    }
    .panel .panel { padding: 0; border: 0; border-radius: 0; box-shadow: none; background: none }
    .panel .panel::before { content: none }
    .eyebrow {
      display: flex;
      align-items: center;
      gap: .55rem;
      color: var(--accent);
      font-size: .75rem;
      font-weight: 750;
      letter-spacing: .13em;
      text-transform: uppercase;
    }
    .eyebrow::before { content: ""; width: 1.45rem; height: 2px; background: currentColor }
    .heading {
      margin-top: .55rem;
      color: var(--ink);
      font-size: clamp(1.85rem, 6vw, 2.65rem);
      line-height: 1.12;
      letter-spacing: -.045em;
      text-wrap: balance;
    }
    .hint { margin-top: .85rem; max-width: 54ch; color: var(--muted) }
    .field { margin-top: 1.35rem }
    .hint + .field { margin-top: 2rem }
    label { display: block; font-size: .925rem; font-weight: 650 }
    input:not([type=hidden]), textarea, select {
      display: block;
      width: 100%;
      min-width: 0;
      min-height: 3rem;
      margin-top: .45rem;
      padding: .7rem .85rem;
      border: 1px solid #79918e;
      border-radius: .65rem;
      background-color: #fbfdfc;
      color: var(--ink);
      font: 400 1rem/1.5 system-ui, sans-serif;
    }
    textarea { resize: vertical }
    small, footer { font-size: .875rem; color: var(--muted) }
    small { display: block; margin-top: .4rem }
    button {
      max-width: 100%;
      min-height: 2.875rem;
      padding: .65rem 1.25rem;
      border: 1px solid transparent;
      border-radius: .7rem;
      background: var(--accent);
      color: #fff;
      font: inherit;
      font-weight: 650;
      overflow-wrap: anywhere;
      cursor: pointer;
    }
    .primary, .login button { margin-top: 1.8rem; box-shadow: 0 3px 6px #114a4220 }
    .login button { width: 100% }
    button:hover { background: #004e44 }
    button:active { background: var(--ink) }
    :focus-visible { outline: 3px solid #164ec7; outline-offset: 3px }
    input:focus, textarea:focus, select:focus { border-color: #164ec7; background-color: #fff }
    footer { justify-content: space-between; margin-top: 1rem }
    footer button { color: var(--ink); background: transparent; border-color: #79918e }
    footer button:hover { background: #dcebe6 }
    [role=alert], [role=status] { margin-block: 1rem; padding: .8rem 1rem; border-radius: .6rem }
    [role=alert] { color: #86271e; background: #ffede6 }
    [role=status] { color: #115247; background: #dbf5e9 }
    @media (max-width: 32rem) {
      main { width: calc(100% - 1.5rem) }
      .primary { width: 100% }
      .panel, .login { border-radius: 1rem }
    }
    @media (forced-colors: active) {
      :focus-visible { outline-color: Highlight }
      button { border-color: ButtonText }
    }
    """>>.
