%% The enclosing HTTP handler owns the form, destination and hidden tokens.
%% Only trusted, checked names may cross into the form's control namespace.
ssr_html(Node, Inputs, Multiline, Values, Writable) ->
    try
        Required = ssr_ui_names(Inputs, Multiline, Values, #{save => Writable}),
        {Body, {Left, _, _}} = ssr_ui_node(Node, 16, {Required, 256, 131072}),
        0 = map_size(Left),
        Body
    catch _:_ -> error(bad_ssr_node) end.

%% A list row sits inside one link owned by the host. It admits text, meters
%% and boxes. Controls have no permission to consume here, and a link cannot
%% contain a disclosure group. A page of full rows fits the response limit.
ssr_item(Node) ->
    try
        {Body, _} = ssr_ui_node(Node, 16, {#{row => true}, 64, 4096}),
        %% The text is the link's only name. Escaping leaves < and > to the
        %% markup, so removing the tags leaves exactly what a reader sees.
        Text = re:replace(Body, <<"<[^>]*>">>, <<>>, [global, {return, binary}]),
        %% Unicode counts these six fillers and blanks as letters or symbols.
        match = re:run(Text, <<"(?![\\x{115F}\\x{1160}\\x{2800}\\x{3164}\\x{FFA0}\\x{1D159}])"
                               "[\\p{L}\\p{N}\\p{P}\\p{S}]">>, [unicode, {capture, none}]),
        Body
    catch _:_ -> error(bad_ssr_node) end.

ssr_ui_names([], _, _, Required) -> Required;
ssr_ui_names([Name | Rest], Multiline, Values, Required)
        when is_binary(Name), byte_size(Name) =< 64, map_size(Required) =< 64,
             not is_map_key(Name, Required) ->
    match = re:run(Name, <<"\\A[a-z][a-z0-9_]*\\z">>, [{capture, none}]),
    Rule = {lists:member(Name, Multiline), maps:get(Name, Values, any)},
    ssr_ui_names(Rest, Multiline, Values, Required#{Name => Rule}).

%% Each control consumes one permission. All branches share both budgets,
%% including empty nodes and select options. Never walk an unbounded spine.
ssr_ui_step({Required, Nodes, Bytes}) when Nodes > 0 ->
    {Required, Nodes - 1, Bytes}.

ssr_ui_string(Bin, {Required, Nodes, Bytes}) when byte_size(Bin) =< Bytes ->
    {ssr_escape(Bin), {Required, Nodes, Bytes - byte_size(Bin)}}.

%% Stored text of any length and with any character. Past the limit it is cut,
%% and U+FFFD stands for a control character, so no value can close the page.
ssr_ui_excerpt(Bin, Whole, Cut, State) ->
    ssr_ui_string(ssr_excerpt(Bin, Whole, Cut), State).

ssr_excerpt(Bin, Whole, Cut) when is_binary(Bin) ->
    Text = case byte_size(Bin) =< Whole of
        true -> Bin;
        false ->
            Start = case unicode:characters_to_binary(binary:part(Bin, 0, Cut)) of
                {incomplete, Before, _} -> Before;
                All when is_binary(All) -> All
            end,
            <<Start/binary, "…"/utf8>>
    end,
    re:replace(Text, <<"[\\x00-\\x08\\x0B\\x0C\\x0E-\\x1F\\x7F]">>, <<16#FFFD/utf8>>,
               [global, {return, binary}]).

ssr_ui_label(Bin, State) ->
    {Safe, Next} = ssr_ui_string(Bin, State),
    false = string:trim(Bin) =:= <<>>,
    {Safe, Next}.

ssr_ui_node(Node, Depth, State) when Depth > 0 ->
    ssr_ui_render(Node, Depth, ssr_ui_step(State)).

%% Group only adjacent single-line controls within this parent. A view can
%% compute its children, so decide after each node passes the usual checks.
ssr_ui_children([], _, State, Fields, Acc) ->
    {lists:reverse(ssr_ui_fields(Fields, Acc)), State};
ssr_ui_children([Child | Rest], Depth, State, Fields, Acc) ->
    {Html, Next} = ssr_ui_node(Child, Depth, State),
    case Child of
        empty -> ssr_ui_children(Rest, Depth, Next, Fields, Acc);
        _ when element(1, Child) =:= field; element(1, Child) =:= select ->
            ssr_ui_children(Rest, Depth, Next, [Html | Fields], Acc);
        _ -> ssr_ui_children(Rest, Depth, Next, [], [Html | ssr_ui_fields(Fields, Acc)])
    end.

ssr_ui_fields([], Acc) -> Acc;
ssr_ui_fields([One], Acc) -> [One | Acc];
ssr_ui_fields(Fields, Acc) ->
    [[<<"<div class=\"aiv-fields\">">>, lists:reverse(Fields), <<"</div>">>] | Acc].

ssr_ui_render(empty, _, State) -> {[], State};
ssr_ui_render({box, <<"panel">>, Children}, Depth, State) ->
    {Body, Next} = ssr_ui_children(Children, Depth - 1, State, [], []),
    {[<<"<section class=\"panel\">">>, Body, <<"</section>">>], Next};
ssr_ui_render({details, Label, Children}, Depth, {Rules, _, _} = State)
        when not is_map_key(row, Rules) ->
    {Title, S1} = ssr_ui_label(Label, State),
    %% Collapsed controls still belong to the enclosing form.
    {Body, Next} = ssr_ui_children(Children, Depth - 1, S1, [], []),
    {[<<"<details><summary dir=\"auto\">">>, Title, <<"</summary>">>,
      Body, <<"</details>">>], Next};
ssr_ui_render({meter, Completed, Total}, _, State)
        when is_integer(Completed), is_integer(Total), Completed >= 0,
             Total > 0, Completed =< Total, Total =< 9007199254740991 ->
    %% Keep both ends of the scale exact in the browser's numeric format.
    {Count, S1} = ssr_ui_string(integer_to_binary(Completed), State),
    {Max, Next} = ssr_ui_string(integer_to_binary(Total), S1),
    {[<<"<div class=\"meter\"><meter min=\"0\" max=\"">>, Max,
      <<"\" value=\"">>, Count, <<"\" aria-label=\"Progress\" aria-valuetext=\"">>,
      Count, <<" of ">>, Max, <<"\"></meter><span aria-hidden=\"true\">">>,
      Count, <<" / ">>, Max, <<"</span></div>">>], Next};
ssr_ui_render({text, Style, Value}, _, State) ->
    {Open, Close} = case Style of
        <<"eyebrow">> -> {<<"<p class=\"eyebrow\" dir=\"auto\">">>, <<"</p>">>};
        <<"heading">> when is_map_key(row, element(1, State)) ->
            {<<"<h2 class=\"heading\" dir=\"auto\">">>, <<"</h2>">>};
        <<"heading">> -> {<<"<h1 class=\"heading\" dir=\"auto\">">>, <<"</h1>">>};
        <<"hint">> -> {<<"<p class=\"hint\" dir=\"auto\">">>, <<"</p>">>}
    end,
    %% A row that does not fit shows its key. A page has nothing else to show, so
    %% one text takes at most half of what is left and leaves room for the rest.
    {Text, Next} = case State of
        {Rules, _, _} when is_map_key(row, Rules) -> ssr_ui_string(Value, State);
        {_, _, Bytes} -> ssr_ui_excerpt(Value, Bytes div 2, Bytes div 4, State)
    end,
    {[Open, Text, Close], Next};
ssr_ui_render({field, <<"field">>, Name, Label, Value, Hint}, _, State) ->
    case ssr_carries(field, Value) of
        true -> ssr_ui_entry(field, Name, Label, Value, Hint, State);
        false -> ssr_ui_kept(Name, Label, false, Value, State)
    end;
ssr_ui_render({area, <<"area">>, Name, Label, Value, Hint}, _, State) ->
    case ssr_carries(area, Value) of
        true -> ssr_ui_entry(area, Name, Label, Value, Hint, State);
        false -> ssr_ui_kept(Name, Label, true, Value, State)
    end;
ssr_ui_render({select, <<"field">>, Name, Label, Value, Options}, _, State) when is_binary(Value) ->
    case lists:keymember(Value, 2, Options) of
        true ->
            {Start, S1} = ssr_ui_control(Name, Label, false, Value, State),
            {Items, Next} = ssr_ui_options(Options, Value, S1, #{}, []),
            {[Start, <<"<select">>, ssr_ui_attrs(Name), <<">">>, Items, <<"</select></div>">>], Next};
        false -> ssr_ui_kept(Name, Label, false, Value, State)
    end;
ssr_ui_render({action, <<"primary">>, Label, <<"save">>, 0, <<>>, false, []}, _, State) ->
    {Required, Nodes, Bytes} = State,
    {Writable, Left} = maps:take(save, Required),
    {Text, Next} = ssr_ui_label(Label, {Left, Nodes, Bytes}),
    case Writable of
        true -> {[<<"<button type=\"submit\" class=\"primary\" dir=\"auto\">">>,
                  Text, <<"</button>">>], Next};
        false -> {[], Next}
    end.

%% What a form can send back unchanged. A browser drops line breaks from one
%% line, stored text in several lines uses LF, and ssr_byte takes no controls.
ssr_carries(_, Value) when is_binary(Value), byte_size(Value) > 4096 -> false;
ssr_carries(Kind, Value) when is_binary(Value) ->
    Refused = case Kind of
        field -> <<"[\\x00-\\x1F\\x7F]">>;
        area -> <<"[\\x00-\\x09\\x0B-\\x1F\\x7F]">>
    end,
    re:run(Value, Refused, [{capture, none}]) =:= nomatch.

%% The inputs that a view shows as text, with their values. The form has no
%% control for them, so ssr_complete takes them from the stored record.
ssr_kept({box, _, Children}) -> lists:flatmap(fun ssr_kept/1, Children);
ssr_kept({details, _, Children}) -> lists:flatmap(fun ssr_kept/1, Children);
ssr_kept({select, _, Name, _, Value, Options}) ->
    [{Name, Value} || not lists:keymember(Value, 2, Options)];
ssr_kept({Kind, _, Name, _, Value, _}) when Kind =:= field; Kind =:= area ->
    [{Name, Value} || not ssr_carries(Kind, Value)];
ssr_kept(_) -> [].

ssr_ui_kept(Name, Label, Multiline, Value, State) ->
    {Text, S1} = ssr_ui_permit(Name, Label, Multiline, Value, State),
    {Shown, Next} = ssr_ui_excerpt(Value, 4096, 4096, S1),
    {[<<"<div class=\"field\" role=\"group\" aria-labelledby=\"ui-label-">>, Name, <<"\"><strong id=\"ui-label-">>,
      Name, <<"\" dir=\"auto\">">>, Text, <<"</strong><pre class=\"kept\" dir=\"auto\">\n">>, Shown,
      <<"</pre><small>This form cannot hold this value. Saving leaves it as it is.</small></div>">>], Next}.

%% Shared forms must show the exact projection they will reconcile against.
ssr_ui_permit(Name, Label, Multiline, Value, {Required, Nodes, Bytes})
        when is_binary(Name), byte_size(Name) =< 64 ->
    {{Multiline, Expected}, Left} = maps:take(Name, Required),
    true = Expected =:= any orelse Value =:= Expected,
    ssr_ui_label(Label, {Left, Nodes, Bytes}).

ssr_ui_control(Name, Label, Multiline, Value, State) ->
    {Text, Next} = ssr_ui_permit(Name, Label, Multiline, Value, State),
    {[<<"<div class=\"field\"><label for=\"ui-field-">>, Name, <<"\" dir=\"auto\">">>,
      Text, <<"</label>">>], Next}.

ssr_ui_entry(Kind, Name, Label, Value, Hint, State) ->
    {Start, S1} = ssr_ui_control(Name, Label, Kind =:= area, Value, State),
    {Safe, S2} = ssr_ui_string(Value, S1),
    {Help, Next} = ssr_ui_string(Hint, S2),
    {Description, Note} = case Hint of
        <<>> -> {[], []};
        _ -> {[<<" aria-describedby=\"ui-hint-">>, Name, <<"\"">>],
              [<<"<small id=\"ui-hint-">>, Name, <<"\" dir=\"auto\">">>, Help, <<"</small>">>]}
    end,
    Attrs = [ssr_ui_attrs(Name), Description],
    Control = case Kind of
        field -> [<<"<input type=\"text\"">>, Attrs, <<" value=\"">>, Safe, <<"\">">>];
        %% HTML consumes the first LF immediately after the opening tag.
        area -> [<<"<textarea class=\"area\" rows=\"6\"">>, Attrs,
                 <<">\n">>, Safe, <<"</textarea>">>]
    end,
    {[Start, Control, Note, <<"</div>">>], Next}.

ssr_ui_attrs(Name) ->
    [<<" id=\"ui-field-">>, Name, <<"\" name=\"">>, Name, <<"\" dir=\"auto\"">>].

ssr_ui_options([], Value, State, Seen, Acc) when is_map_key(Value, Seen) ->
    {lists:reverse(Acc), State};
ssr_ui_options([{option, Key, Label} | Rest], Value, State, Seen, Acc)
        when is_binary(Key), byte_size(Key) =< 131072, not is_map_key(Key, Seen) ->
    {Safe, S1} = ssr_ui_string(Key, ssr_ui_step(State)),
    true = ssr_carries(field, Key),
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

%% Only modern bundles include this enhancement. Native block flow and the
%% intrinsic grid below still apply when a browser ignores the query.
-ifdef(AIV_SSR_MODERN).
-define(SSR_EXTRA_CSS, """

    .panel, details, .login { container-type: inline-size }
    @container (min-width: 34rem) {
      .login label,
      .panel > .field:has(> input, > select),
      details > .field:has(> input, > select) {
        display: grid;
        grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
        align-items: center;
        column-gap: 1rem;
      }
      .login input, .panel > .field input, .panel > .field select,
      details > .field input, details > .field select { margin-top: 0 }
      .field small { grid-column: 2 }
    }
    """).
-else.
-define(SSR_EXTRA_CSS, "").
-endif.

-ifdef(AIV_SSR_ROWS).
-define(SSR_ROWS_CSS, """

    .rows { display: grid; gap: 1rem; margin: 0; padding: 0; list-style: none }
    .rows > li { min-width: 0 }
    .rows a { display: block; padding: 1rem 1.25rem; color: inherit; text-decoration: none }
    .rows a:hover { border-color: var(--accent) }
    .rows a::before { content: none }
    .rows .heading { margin-top: .35rem; font-size: 1.15rem; letter-spacing: normal }
    nav { display: flex; flex-wrap: wrap; gap: 1rem; margin-block: 1rem }
    nav a { color: var(--accent); font-weight: 650 }
    """).
-else.
-define(SSR_ROWS_CSS, "").
-endif.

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
      overflow-wrap: break-word;
      overflow-wrap: anywhere;
    }
    main {
      width: calc(100% - 1.5rem);
      max-width: 42rem;
      margin: 0 auto;
      padding-block: clamp(1.25rem, 7vh, 5rem) 2rem;
    }
    main.workspace { max-width: 56rem }
    header > *, footer > *, .aiv-live > *, .aiv-peers > *, .meter > * {
      min-width: 0;
      max-width: 100%;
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
    header span {
      margin-inline-start: auto;
      padding: .3rem .75rem;
      border: 1px solid var(--edge);
      border-radius: 2rem;
      background: #ffffffa6;
      color: var(--muted);
      font-size: .8125rem;
      font-weight: 600;
      font-variant-numeric: tabular-nums;
      letter-spacing: normal;
    }
    .panel, .login {
      position: relative;
      isolation: isolate;
      padding: clamp(1rem, 6vw, 3rem);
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
    .hint, .login p { margin-top: .85rem; max-width: 54ch; color: var(--muted) }
    .field, .aiv-fields, details { margin-top: 1.35rem; min-width: 0 }
    .hint + .field, .hint + .aiv-fields, .login label { margin-top: 2rem }
    .aiv-fields {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr));
      gap: 1.35rem 1rem;
    }
    .aiv-fields > .field { margin-top: 0 }
    details {
      padding-inline: 1rem;
      border: 1px solid var(--edge);
      border-radius: .85rem;
      background: #f6faf8;
    }
    summary {
      padding-block: .8rem;
      color: var(--ink);
      font-weight: 650;
      cursor: pointer;
    }
    summary::marker, summary:hover { color: var(--accent) }
    details[open] { padding-bottom: 1rem }
    details[open] > summary { border-bottom: 1px solid var(--edge) }
    details details {
      margin-top: .75rem;
      padding-inline: 0;
      border-width: 1px 0 0;
      border-radius: 0;
    }
    details > summary + .field, details > summary + .aiv-fields { margin-top: 1rem }
    .meter {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: .35rem 1rem;
      margin-top: 1.25rem;
      color: var(--accent);
      font-size: .875rem;
      font-weight: 650;
      font-variant-numeric: tabular-nums;
    }
    meter { flex: 1 1 8rem; min-width: 0; height: 1rem; accent-color: var(--accent) }
    meter::-webkit-meter-bar { background: #e2eeea; border: 0 }
    meter::-webkit-meter-optimum-value { background: var(--accent) }
    meter::-moz-meter-bar { background: var(--accent) }
    label, .field > strong { display: block; font-size: .925rem; font-weight: 650 }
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
    textarea.area { min-height: 8rem; resize: vertical; overflow-wrap: anywhere; line-height: 1.6 }
    select { max-width: 100%; padding-inline-end: 2rem; cursor: pointer; text-overflow: ellipsis }
    input:hover, textarea:hover, select:hover { border-color: var(--accent) }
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
    .primary { min-width: min(100%, 14rem) }
    .login button { width: 100% }
    button:hover { background: #004e44 }
    button:active { background: var(--ink) }
    :focus-visible { outline: 3px solid #164ec7; outline-offset: 3px }
    input:focus, textarea:focus, select:focus { border-color: #164ec7; background-color: #fff }
    footer { justify-content: space-between; margin-top: 1rem }
    footer button { color: var(--ink); background: transparent; border-color: #79918e }
    footer button:hover { background: #dcebe6 }
    [role=alert], [role=status], .notice, .conflict {
      margin-block: 1rem;
      padding: .9rem 1rem;
      border-radius: .75rem;
    }
    [role=status], .notice { color: #115247; background: #dbf5e9 }
    .notice { border-inline-start: .25rem solid var(--accent) }
    [role=alert] { color: #86271e; background: #ffede6 }
    .conflict {
      color: #603607;
      background: #fff5dd;
      border: 1px solid #e6c68b;
      border-inline-start: .25rem solid #a6600a;
    }
    .conflict h2 { font-size: 1.15rem; margin-bottom: .35rem }
    .conflict h3 { text-transform: capitalize; margin: 1rem 0 0; overflow-wrap: anywhere }
    .conflict a { color: #593001; text-underline-offset: .18em }
    .editor fieldset { border: 0; margin: 0; padding: 0; min-width: 0 }
    .editor :disabled { color: var(--ink); opacity: 1 }
    .aiv-live:not([hidden]), .aiv-peers {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: .5rem;
    }
    #aiv-status {
      flex: 1 1 14rem;
      min-width: 0;
      margin: 0;
      padding: 0;
      color: var(--muted);
      background: transparent;
      font-size: .875rem;
      font-weight: 600;
    }
    #aiv-status:not(:empty):not([hidden]) {
      display: flex;
      align-items: center;
      gap: .7rem;
      padding: .7rem 1rem;
      margin-bottom: 1rem;
      min-height: 2.875rem;
    }
    #aiv-status:not(:empty)::before {
      content: "";
      flex: 0 0 .55rem;
      height: .55rem;
      border-radius: 50%;
      background: currentColor;
      box-shadow: 0 0 0 4px #ffffff90;
    }
    #aiv-status[data-state=online] { background: #d7f0e5; color: #0c5845 }
    #aiv-status[data-state=pending] { background: #dfedfb; color: #1c4981 }
    #aiv-status[data-state=restored] { background: #ece7fc; color: #523398 }
    #aiv-status[data-state=offline], #aiv-status[data-state=review] {
      background: #fff1ce;
      color: #704305;
    }
    #aiv-status[data-state=denied] { background: #ffede6; color: #86271e }
    #aiv-status[data-state=pending]::before, #aiv-status[data-state=offline]::before {
      background: transparent;
      border: 2px solid currentColor;
    }
    #aiv-autosave, #aiv-discard {
      margin-bottom: 1rem;
      padding-inline: 1rem;
      font-size: .875rem;
    }
    #aiv-autosave[aria-pressed=false] {
      border-color: #79918e;
      background: transparent;
      color: var(--ink);
    }
    #aiv-autosave[aria-pressed=false]:hover { background: #dcebe6 }
    #aiv-discard {
      margin: 0 0 1rem auto;
      border-color: #b47d72;
      background: #fff;
      color: #842e20;
    }
    #aiv-discard:hover { background: #ffede6 }
    .aiv-peers {
      position: relative;
      margin-top: .8rem;
      pointer-events: none;
      user-select: none;
    }
    .aiv-color-0 { --aiv-peer: #7044c1 }
    .aiv-color-1 { --aiv-peer: #b22761 }
    .aiv-color-2 { --aiv-peer: #076790 }
    .aiv-color-3 { --aiv-peer: #a04b0b }
    .aiv-color-4 { --aiv-peer: #006657 }
    .aiv-color-5 { --aiv-peer: #344cbb }
    .aiv-peer-label {
      display: flex;
      align-items: center;
      gap: .5rem;
      padding: .3rem .65rem;
      border: 1px solid var(--edge);
      border-radius: .75rem;
      background: #fff;
      color: var(--ink);
      font-size: .8125rem;
      font-variant-numeric: tabular-nums;
    }
    .aiv-peer-label::before {
      content: "";
      flex: 0 0 .6rem;
      height: .6rem;
      border-radius: 50%;
      background: var(--aiv-peer);
    }
    .aiv-cursors {
      position: absolute;
      z-index: 1;
      contain: strict;
      overflow: hidden;
      border-radius: .55rem;
      pointer-events: none;
    }
    .aiv-mirror {
      position: absolute;
      inset: 0 0 auto;
      visibility: hidden;
      unicode-bidi: plaintext;
      overflow-wrap: break-word;
    }
    .aiv-cursor, .aiv-selection { position: absolute; background: var(--aiv-peer) }
    .aiv-cursor { z-index: 1; box-shadow: 0 0 0 1px #ffffffb3 }
    .aiv-cursor::before {
      content: "";
      position: absolute;
      left: -3px;
      top: -6px;
      width: 8px;
      height: 7px;
      border-radius: 3px 3px 50% 50%;
      background: inherit;
    }
    .aiv-selection { opacity: .18 }
    .comparison {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
      gap: 1rem;
      margin-block: 1rem;
    }
    .comparison > * { min-width: 0 }
    .comparison pre, .kept {
      margin: .4rem 0 0;
      padding: .85rem;
      border: 1px solid var(--edge);
      border-radius: .65rem;
      color: var(--ink);
      background: #fff;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
      tab-size: 4;
      font: .875rem/1.6 ui-monospace, monospace;
    }
    @media (forced-colors: active) {
      :focus-visible { outline-color: Highlight }
      button { border-color: ButtonText }
      .aiv-cursor, .aiv-selection, .aiv-peer-label::before {
        forced-color-adjust: none;
        background: Highlight;
      }
    }
    """, ?SSR_EXTRA_CSS, ?SSR_ROWS_CSS>>.
