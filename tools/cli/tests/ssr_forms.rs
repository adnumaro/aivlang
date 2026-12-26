#![cfg(feature = "server")]
//! Exercise the shipped URL-encoded form decoder in OTP, without a listener or database.
use std::fs;

#[test]
fn ssr_forms_accept_only_the_declared_fields_and_decode_values_once() {
    let dir = tempfile::tempdir().unwrap();
    let source = [
        "#!/usr/bin/env escript\n-mode(compile).\n-define(AIV_SSR, true).",
        include_str!("../../../packages/http/ssr_form.hrl"),
        r#"
ssr_decode(Body, Names) -> ssr_decode(Body, Names, [], []).

main([]) ->
    Title = [<<"title">>],
    Fields = [<<"title">>, <<"version">>, <<"csrf">>],
    %% Input order is irrelevant. Delimiters in values remain data.
    Expected = #{<<"title">> => <<"Café + 🌊 & <tag> 'O''Neil'; = %26"/utf8>>,
                 <<"version">> => <<"42">>, <<"csrf">> => <<"example">>},
    Expected = ssr_decode(<<"csrf=example&title=Caf%C3%A9+%2b+%f0%9F%8C%8A+%26+%3Ctag%3E+"
                            "%27O%27%27Neil%27%3B+%3D+%2526&version=42">>, Fields),
    %% The application decides whether empty strings have meaning.
    Empty = #{<<"title">> => <<>>},
    Empty = ssr_decode(<<"title=">>, Title),
    #{<<"title">> := <<"%0A + &csrf=x">>} =
        ssr_decode(<<"title=%250A+%2B+%26csrf%3Dx">>, Title),

    [reject(Body, Title) || Body <- [
        <<>>, <<"title">>, <<"=x">>, <<"name=t">>, <<"title=x&notes=y">>,
        <<"title=x&title=y">>, <<"title=x&title=x">>, <<"title=x&">>, <<"&title=x">>,
        <<"tit%6Ce=x">>, <<"%74itle=x">>, <<"tit+le=x">>, <<"title=x&%74itle=y">>,
        <<"title=%">>, <<"title=%0">>, <<"title=%ff">>, <<"title=%g0">>, <<"title=%0g">>,
        <<"title=%C0%AF">>, <<"title=%C3">>, <<"title=%ED%A0%80">>, <<"title=", 255>>
    ]],
    reject(<<"title=x&csrf=y">>, Fields),
    reject(<<"title=x&csrf=y&version=1&csrf=z">>, Fields),
    [begin
        reject(<<"title=", N>>, Title),
        reject(<<"title=%", (binary:encode_hex(<<N>>))/binary>>, Title)
    end || N <- [127 | lists:seq(0, 31)]],

    Areas = [<<"body">>],
    PairNames = Title ++ Areas,
    #{<<"body">> := <<"one\ntwo\nthree">>} =
        ssr_decode(<<"title=x&body=one%0D%0Atwo%0Athree">>, PairNames, Areas, []),
    [begin
        try ssr_decode(Bad, PairNames, Areas, []) of
            _ -> error(unexpected_multiline)
        catch _:_ -> ok end
    end || Bad <- [<<"title=x&body=one%0Dtwo">>, <<"title=x%0A&body=ok">>,
                   <<"title=x&body=%00">>, <<"title=x&body=%09">>]],

    %% Distinguish the decoded UTF-8 byte limit from character and wire counts.
    Utf8 = binary:copy(<<"%C3%A9">>, 2048),
    #{<<"title">> := Value} = ssr_decode(<<"title=", Utf8/binary>>, Title),
    4096 = byte_size(Value),
    reject(<<"title=", Utf8/binary, "x">>, Title),
    Pair = [<<"a">>, <<"b">>],
    A = binary:copy(<<"%41">>, 4096),
    Limit = <<"a=", A/binary, "&b=", A/binary>>,
    #{<<"a">> := Decoded, <<"b">> := Decoded} = ssr_decode(Limit, Pair),
    4096 = byte_size(Decoded),
    reject(<<Limit/binary, "b">>, Pair),
    reject(binary:copy(<<"a">>, 24583), Pair),
    %% A line break takes six characters on the way and one byte afterwards.
    Lines = binary:copy(<<"%0D%0A">>, 4096),
    Breaks = binary:copy(<<"\n">>, 4096),
    #{<<"body">> := Breaks} = ssr_decode(<<"body=", Lines/binary>>, Areas, Areas, []),

    %% Only a name that the caller lists may be absent.
    Partial = #{<<"title">> => <<"x">>},
    Partial = ssr_decode(<<"title=x">>, PairNames, Areas, Areas),
    refused = try ssr_decode(<<"body=x">>, PairNames, Areas, Areas) catch _:_ -> refused end,

    Names = [<<"n", (integer_to_binary(I))/binary>> || I <- lists:seq(1, 18)],
    Full = iolist_to_binary(lists:join(<<"&">>, [[K, <<"=x">>] || K <- Names])),
    18 = map_size(ssr_decode(Full, Names)),
    reject(<<Full/binary, "&extra=x">>, [<<"extra">> | Names]),
    reject(<<>>, []),
    io:put_chars("ok\n").

reject(Body, Names) ->
    try ssr_decode(Body, Names) of
        _ -> error({unexpected_accept, binary:part(Body, 0, min(64, byte_size(Body)))})
    catch _:_ -> ok end.
"#,
    ]
    .join("\n");
    fs::write(dir.path().join("forms.escript"), source).unwrap();
    let output = aivlang::beam_command("escript", &[])
        .current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("forms.escript")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"ok\n");
}

/// The page shows a field of up to 4,096 bytes. A browser writes each byte of an
/// accented letter as three characters, so two such fields take 24,576.
#[test]
fn a_form_with_two_full_fields_can_be_saved() {
    let dir = tempfile::tempdir().unwrap();
    let source = [
        "#!/usr/bin/env escript\n-mode(compile).",
        include_str!("../../../packages/http/ssr_form.hrl"),
        r#"
ssr_decode(Body, Names) -> ssr_decode(Body, Names, [], []).

main([]) ->
    Wire = binary:copy(<<"%C3%A9">>, 2048),
    Text = binary:copy(<<"é"/utf8>>, 2048),
    #{<<"title">> := Text, <<"body">> := Text} =
        ssr_decode(<<"title=", Wire/binary, "&body=", Wire/binary>>, [<<"title">>, <<"body">>]),
    io:put_chars("ok\n").
"#,
    ]
    .join("\n");
    fs::write(dir.path().join("forms.escript"), source).unwrap();
    let output = aivlang::beam_command("escript", &[])
        .current_dir(dir.path())
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("forms.escript")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"ok\n");
}
