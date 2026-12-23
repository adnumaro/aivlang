//! Check the typed text API against decoded UTF-8 input on BEAM.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn text_bytes_counts_utf8_without_normalizing_or_counting_scalars() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n",
    )
    .unwrap();
    let file = root.join("src/main.aivl");
    let source = r#"main row =
  let s = row@value("")
  #{bytes:text.bytes(s),scalars:text.length(s)}
"#;
    fs::write(&file, source).unwrap();
    let kit = || {
        let mut command = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[]);
        command.current_dir(root).env("ERL_FLAGS", "+S 1:1 +A 1");
        command
    };
    for (topic, include, exclude) in [
        ("--text=bytes", "text.bytes", "text.length"),
        ("--text=length", "text.length", "text.bytes"),
    ] {
        let lesson = kit().args(["teach", topic]).output().unwrap();
        assert!(lesson.status.success(), "{lesson:?}");
        let tip = String::from_utf8(lesson.stdout).unwrap();
        assert!(tip.contains(include) && !tip.contains(exclude), "{tip}");
    }
    let query = kit()
        .args([
            "discover",
            "main.main",
            "--args",
            "String",
            "--to",
            "Int",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(query.status.success(), "{query:?}");
    let menu: Value = serde_json::from_slice(&query.stdout).unwrap();
    assert!(
        menu["functions"].as_array().unwrap().contains(&json!({
            "operation":"aiv/text.bytes","signature":"text.bytes(String)->Int"
        })),
        "{menu}"
    );

    // The final three strings have the same scalar count on both sides of 4 KiB.
    let prefix = "a".repeat(4094);
    let cases = [
        ("".to_owned(), 0, 0),
        ("Aiv".to_owned(), 3, 3),
        ("🦀".to_owned(), 4, 1),
        ("é".to_owned(), 2, 1),
        ("e\u{301}".to_owned(), 3, 2),
        (format!("{prefix}a"), 4095, 4095),
        (format!("{prefix}é"), 4096, 4095),
        (format!("{prefix}界"), 4097, 4095),
    ];
    let mut child = kit()
        .arg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (text, _, _) in &cases {
        writeln!(input, "{}", json!({"value":text})).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows = String::from_utf8(output.stdout).unwrap();
    assert_eq!(rows.lines().count(), cases.len());
    for (line, (_, bytes, scalars)) in rows.lines().zip(cases) {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(row, json!({"bytes":bytes, "scalars":scalars}));
    }

    fs::write(file, source.replace("text.bytes(s)", "text.bytes(1)")).unwrap();
    let invalid = kit().args(["check", "--json"]).output().unwrap();
    assert!(!invalid.status.success(), "{invalid:?}");
    let error: Value = serde_json::from_slice(&invalid.stderr).unwrap();
    assert_eq!(error["code"], "T001", "{error}");
}

#[test]
fn literal_and_decoded_noncharacters_agree_in_edition_four() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n",
    )
    .unwrap();
    let source = r#"main row =
  let s = row@value("")
  let pair = "\u{fffe}\u{ffff}"
  #{same:s == pair,width:text.bytes(pair),result:tag(s),escaped:"\\u{ffff}"}

tag s:String = case s
  "\u{fffe}\u{ffff}" -> "pair"
  "\u{ffff}" as prefix <> tail if prefix <> tail == s -> "last"
  "X" as prefix <> tail if prefix <> tail == s -> "ascii"
  "中" as prefix <> tail if tail <> prefix == "x中" -> prefix
  _ -> "other"
"#;
    fs::write(root.join("src/main.aivl"), source).unwrap();
    let mut child = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[])
        .current_dir(root)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = br#"{"value":"\ufffe\uffff"}
{"value":"\uffff"}
{"value":"\\u{ffff}"}
{"value":"Xabc"}
{"value":"\uffffa"}
{"value":"\u4e2dx"}
{"value":"\u4e2dy"}
"#;
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows = String::from_utf8(output.stdout).unwrap();
    let replies: Vec<Value> = rows
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let expected = ["pair", "last", "other", "ascii", "last", "中", "other"].map(
        |result| json!({"same": result=="pair", "width":6, "result":result, "escaped":r"\u{ffff}"}),
    );
    assert_eq!(replies, expected);
}

/// `False` past a limit is the convention of re:run/3. A pattern that explodes
/// reaches the step limit. A long text reaches the level limit where the levels
/// would take more than 16 MB, which depends on the groups of the pattern.
#[test]
fn a_long_text_fits_a_repeated_group_and_an_explosion_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.aivl"),
        "main row =\n  let s = row@text(\"\")\n  let pattern = row@pattern(\"\")\n  #{fits:text.matches(s,pattern)}\n",
    )
    .unwrap();
    let groups = |count| format!("^(a)+$|{}", "()".repeat(count));
    let (inside, outside) = (groups(30), groups(40));
    // A bracket that captures nothing takes no memory and lowers no limit.
    let literal = format!("^(ab)+$|[{}]x", "(".repeat(900));
    let plain = format!("^(ab)+$|{}", "(?:)".repeat(250));
    let cases = [
        ("^(ab)+$", "ab".repeat(16 * 1024), true),
        ("^(ab)+$", "ab".repeat(20 * 1024), false),
        (inside.as_str(), "a".repeat(4096), true),
        (outside.as_str(), "a".repeat(4096), false),
        (literal.as_str(), "ab".repeat(1024), true),
        (plain.as_str(), "ab".repeat(2048), true),
        ("^(ab)+$", "ab".repeat(2048), true),
        ("^(a|b)+$", "ab".repeat(2048), true),
        ("^([a-z]+ ?)+$", "ab ".repeat(1365), true),
        (r"^([a-z]+\.)*[a-z]+$", "ab.a".repeat(1024), true),
        ("^(((((a)))))+$", "a".repeat(4096), true),
        ("^(ab)+$", "ab".repeat(2048) + "a", false),
        ("^(a+)+$", "a".repeat(30) + "!", false),
        // The last a fits. The step limit ends the search before it is tried,
        // and OTP's own limit of ten million steps would not.
        ("(a+)+b|a$", "a".repeat(20), false),
    ];
    let mut child = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[])
        .arg("run")
        .current_dir(root)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (pattern, text, _) in &cases {
        // A program that died cannot read. Its status and output say why below.
        let _ = writeln!(input, "{}", json!({"pattern":pattern, "text":text}));
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows = String::from_utf8(output.stdout).unwrap();
    assert_eq!(rows.lines().count(), cases.len());
    for (line, (pattern, text, fits)) in rows.lines().zip(cases) {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(
            row,
            json!({"fits":fits}),
            "{pattern} on {} bytes",
            text.len()
        );
    }
}

const GROUPS: &str = r#"#!/usr/bin/env escript
%%! -noinput -kernel logger_level none
main([]) ->
    {ok, M, Beam} = compile:file("aiv_json.erl", [binary, report]),
    {module, M} = code:load_binary(M, "aiv_json.erl", Beam),
    %% What `matches` allows the engine for one pattern.
    Levels = fun(Regex) ->
        put(run, fun(_, _, Limits) -> put(limits, Limits), match end),
        true = M:matches(<<"a">>, Regex),
        proplists:get_value(match_limit_recursion, get(limits))
    end,
    Allowed = fun(Groups) -> 16777216 div (3 * (144 + 16 * Groups)) end,
    Many = fun(Text, N) -> binary:copy(Text, N) end,
    Counted = [
        {0, <<>>}, {1, <<"^(ab)+$">>}, {1, <<"()">>}, {512, Many(<<"()">>, 512)},
        %% Brackets that open no group.
        {0, <<"[(((]x">>}, {1, <<"\\((a)\\)">>}, {0, <<"(?:a)(?i)(?=b)(?>c)">>}, {1, <<"(?#(()a(b)">>},
        %% What the pattern leaves open: a quote and a comment.
        {0, <<"\\Q(((">>}, {1, <<"(a)\\Q(">>}, {1, <<"\\Q(\\E(a)">>}, {1, <<"(?x)(a) # (b)">>}, {1, <<"(?x)(a)#">>},
        {1, <<"(?xx)[a (](b)#(">>}, {1, <<"(a)#">>},
        %% Names, repeated numbers and options.
        {3, <<"(?<n>a)(?'m'b)(?P<k>c)">>}, {2, <<"(?J)(?<n>a)|(?<n>b)">>}, {3, <<"(?|(a)|(b)(c))(d)">>},
        {1, <<"(?n)(a)(?<z>b)">>}, {2, <<"(?i)(a)(?-i)(b)">>}, {2, <<"(?<a>x)(?(<a>)(y))">>},
        {2, <<"(?(?=(a))b|(c))">>}, {4, <<"(a)(?=(b))(?<!(c))(?>(d))">>},
        %% Recursion, references, an early end and a skipped group.
        {1, <<"(?R)?(a)">>}, {2, <<"(a(?2)?)(b)">>}, {1, <<"(a)\\1\\g{-1}">>}, {1, <<"(*ACCEPT)(a)">>},
        {2, <<"(a)\\K(b)">>}, {1, <<"a{2,3}(b){0}">>}, {1, <<"(é)\\x{e9}"/utf8>>}, {1, <<"(a)", 0, "[(]">>}],
    %% An item that has to come first counts every bracket, its own too.
    First = [
        {2, <<"(*UTF)(a)">>}, {3, <<"(*UCP)(a)[(]">>}, {2, <<"(*CR)(a)">>}, {3, <<"(*LIMIT_MATCH=5)(a)\\(">>},
        {3, <<"(*LIMIT_HEAP=5000)(a)(?:b)">>}, {4, <<"(*UTF)(*UCP)(a)(b)">>}],
    [{Regex, true} = {Regex, Levels(Regex) =:= Allowed(N)} || {N, Regex} <- Counted ++ First],
    %% All levels together take a third of 16 MB. The engine ends the process of a
    %% match that needs more than LIMIT_HEAP, in KiB, and else reports a miss.
    Held = fun(Regex, Limits) ->
        {_, Ref} = spawn_monitor(fun() ->
            {ok, P} = re:compile([<<"(*LIMIT_HEAP=5463)">>, Regex], [unicode]),
            exit({answer, re:run(Many(<<"a">>, 60000), P, Limits)}) end),
        receive {'DOWN', Ref, _, _, {answer, Answer}} -> Answer; {'DOWN', Ref, _, _, _} -> ended end
    end,
    More = fun(Limits) -> [case L of {match_limit_recursion, N} -> {match_limit_recursion, N + N div 100 + 9};
        _ -> L end || L <- Limits] end,
    [begin
        Regex = iolist_to_binary([Start, Many(<<"|()">>, Groups - G)]),
        true = Levels(Regex) =:= Allowed(Groups),
        {Groups, nomatch, ended} = {Groups, Held(Regex, get(limits)), Held(Regex, More(get(limits)))}
    end || {Groups, G, Start} <- [{0, 0, "^(?:a|aa)+$"}, {1, 1, "^(a)+$"}, {10, 1, "^(a)+$"}, {100, 1, "^(a)+$"}]],
    io:format("ok~n").
"#;

/// `matches` allows as many levels as fit in 16 MB, which depends on the groups.
/// The program reads the limit of each pattern and asks the engine what it takes.
#[test]
fn the_groups_of_a_pattern_set_a_limit_that_holds_16_mb() {
    let source = include_str!("../../../packages/json/aiv_json.erl");
    let (call, seen) = ("re:run(Text, Pattern,", "(get(run))(Text, Pattern,");
    assert_eq!(source.matches(call).count(), 1);
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("aiv_json.erl"), source.replace(call, seen)).unwrap();
    fs::write(dir.path().join("groups.escript"), GROUPS).unwrap();
    let out = Command::new("escript")
        .arg("groups.escript")
        .current_dir(dir.path())
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok\n");
}
