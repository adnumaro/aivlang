#!/usr/bin/env escript
%%! +S 2:2
%% Derive the exceptions from OTP's binary trim, not a generic grapheme splitter.
%% Unicode 17.0, see runtime/native/UNICODE-LICENSE.txt.
%% Replace the last three equations of runtime/native/grapheme.aivl with stdout.
-mode(compile).

main(Args) ->
    "29" = erlang:system_info(otp_release),
    {17, 0} = unicode_util:spec_version(),
    %% CRLF trims as a unit and both halves also trim independently.
    Spaces = lists:usort(lists:flatten(unicode_util:pattern_whitespace())),
    [<<>> = string:trim(<<S/utf8>>) || S <- Spaces],
    [Base] = [S || S <- Spaces, combinable(S)],
    Rows = lists:reverse(scan(0, Base, [])),
    [{First,_}|_] = Rows,
    true = First >= 128,
    Count = lists:sum([Hi-Lo+1 || {Lo, Hi} <- Rows]),
    io:format(standard_error, "OTP 29 / Unicode 17: ~p scalars in ~p ranges after U+~4.16.0B.~n",
              [Count, length(Rows), Base]),
    case Args of
        [] -> ok;
        [File] -> probes(File, Rows)
    end,
    io:put_chars([predicate("separator", Spaces), predicate("can_extend", [Base]),
                  "ranges = \"", [[field(Lo),field(Hi)] || {Lo, Hi} <- Rows], "\"\n"]).

%% Check Extend, ZWJ and SpacingMark after each separator. Reject mixed
%% behavior so a change in the single-base assumption cannot go unnoticed.
combinable(S) ->
    [Keeps] = lists:usort([keeps(S,C) || C <- [16#301,16#200D,16#903]]),
    Keeps.

keeps(S, C) ->
    Bin = <<S/utf8,C/utf8,$x>>,
    Bin =:= string:trim(Bin).

scan(16#110000, _, Rows) -> Rows;
scan(16#D800, Base, Rows) -> scan(16#E000, Base, Rows);
scan(C, S, Rows) ->
    %% Every trailing separator disappears, even in a cluster with Prepend.
    %% A leading separator can survive only when the next scalar extends it.
    L = <<S/utf8,C/utf8,$x>>,
    Leading = string:trim(L),
    Trailing = string:trim(<<$x,C/utf8,S/utf8>>),
    case {Leading, Trailing} of
        {L, <<$x,C/utf8>>} -> scan(C+1, S, add(C, Rows));
        {<<C/utf8,$x>>, <<$x,C/utf8>>} -> scan(C+1, S, Rows);
        {<<"x">>, <<"x">>} ->
            true = lists:member(C, unicode_util:pattern_whitespace()),
            scan(C+1, S, Rows)
    end.

add(C, [{Lo, Hi}|Rest]) when Hi+1 =:= C -> [{Lo, C}|Rest];
add(C, Rows) -> [{C, C}|Rows].

predicate(Name, Values) ->
    [Name," c:Int = ",lists:join(" || ", [["c == ",integer_to_list(C)] || C <- Values]),"\n"].

%% Four base-40 digits (ASCII 48..87) per endpoint. No escapes or delimiters.
field(C) -> [48+(C div Place) rem 40 || Place <- [64000,1600,40,1]].

%% Exercise every protected scalar and the nearest gaps on both targets.
probes(File, Rows) ->
    Values = lists:usort(lists:append([lists:seq(Lo-1,Hi+1) || {Lo,Hi} <- Rows])),
    Codes = [io_lib:format("\\u{~.16B}", [C]) || C <- Values],
    ok = file:write_file(File, ["neighbors = \"",lists:join("|",Codes),"\"\n"]),
    io:format(standard_error, "~p portable trim probes.~n", [length(Values)]).
