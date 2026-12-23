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
    // The engine raises if the levels take more than a third of 16 MB. So a level
    // that grows in another version of OTP ends the program.
    let third = "(*LIMIT_HEAP=5463)";
    let (one, many) = (format!("{third}^(a)+$"), format!("{third}{}", groups(150)));
    // A bracket that captures nothing takes no memory and lowers no limit.
    let literal = format!("^(ab)+$|[{}]x", "(".repeat(900));
    let plain = format!("^(ab)+$|{}", "(?:)".repeat(250));
    let unheld = format!("{third}^(a)+$|{}", "(?:)".repeat(240));
    let cases = [
        ("^(ab)+$", "ab".repeat(16 * 1024), true),
        ("^(ab)+$", "ab".repeat(20 * 1024), false),
        (inside.as_str(), "a".repeat(4096), true),
        (outside.as_str(), "a".repeat(4096), false),
        (one.as_str(), "a".repeat(60_000), false),
        (many.as_str(), "a".repeat(60_000), false),
        (literal.as_str(), "ab".repeat(1024), true),
        (plain.as_str(), "ab".repeat(2048), true),
        (unheld.as_str(), "a".repeat(60_000), false),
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

const CHANGED: &str = r#"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    {ok, M, Beam} = compile:file("aiv_json.erl", [binary, report]),
    {module, M} = code:load_binary(M, "aiv_json.erl", Beam),
    %% One group and five brackets.
    Regex = <<"^(a)+$|[((((]x">>,
    {ok, Real} = re:compile(Regex, [unicode]),
    Levels = fun(Pattern) ->
        put(compile, fun(_, _) -> {ok, Pattern} end),
        put(run, fun(_, _, Limits) ->
            put(levels, proplists:get_value(match_limit_recursion, Limits)), match end),
        true = M:matches(<<"a">>, Regex),
        get(levels)
    end,
    34952 = Levels(Real),
    [{24966, _} = {Levels(Pattern), Pattern} || Pattern <- [
        setelement(2, Real, make_ref()), setelement(2, Real, groups), setelement(2, Real, 1.0),
        setelement(2, Real, -9), setelement(2, Real, 1 bsl 40), {re_pattern, make_ref()},
        erlang:append_element(Real, 0)]],
    io:format("ok~n").
"#;

/// OTP may change every field of a compiled pattern but the first. Then the
/// limit falls back to one group for each bracket and `matches` still answers.
#[test]
fn a_changed_pattern_of_otp_gives_the_cautious_limit() {
    let mut source = include_str!("../../../packages/json/aiv_json.erl").to_owned();
    for (call, fake) in [
        ("re:compile(", "(get(compile))("),
        ("re:run(", "(get(run))("),
    ] {
        assert_eq!(source.matches(call).count(), 1, "{call}");
        source = source.replace(call, fake);
    }
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("aiv_json.erl"), source).unwrap();
    fs::write(dir.path().join("changed.escript"), CHANGED).unwrap();
    let out = Command::new("escript")
        .arg("changed.escript")
        .current_dir(dir.path())
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok\n");
}
