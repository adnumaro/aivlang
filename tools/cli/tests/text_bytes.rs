//! Check the typed text API against decoded UTF-8 input on BEAM.
mod projects;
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
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n");
    let file = root.join("src/main.aivl");
    let source = r#"main row =
  s = row@value("")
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
        ("--text=trim", "text.nonblank", "text.bytes"),
        ("--text=matches", "text.matches", "text.bytes"),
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

    fs::write(file, source.replace("text.bytes(s)", "text.bytes(True)")).unwrap();
    let invalid = kit().args(["check", "--json"]).output().unwrap();
    assert!(!invalid.status.success(), "{invalid:?}");
    let error: Value = serde_json::from_slice(&invalid.stderr).unwrap();
    assert_eq!(error["code"], "T001", "{error}");
}

#[test]
fn literal_and_decoded_noncharacters_agree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n");
    let source = r#"main row =
  s = row@value("")
  pair = "\u{fffe}\u{ffff}"
  #{same:s == pair,width:text.bytes(pair),result:tag(s),escaped:"\\u{ffff}"}

tag s = case s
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
/// reaches the budget of reductions. A long text reaches the level limit where the
/// levels would take more than 16 MB, which depends on the groups of the pattern.
#[test]
fn a_long_text_fits_a_repeated_group_and_an_explosion_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json','aiv/text']\n");
    fs::write(
        root.join("src/main.aivl"),
        "main row =\n  s = row@text(\"\")\n  pattern = row@pattern(\"\")\n  #{fits:text.matches(s,pattern)}\n",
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
        // One digit apart, 999,877 and 1,000,230 reductions of 1,000,000. If a new
        // version of OTP counts in another way, look at the budget again.
        (r"\d+-|!$", "1".repeat(5651) + "!", true),
        (r"\d+-|!$", "1".repeat(5652) + "!", false),
        // The last a fits. On 20 letters the engine gets there within the budget.
        ("(a+)+b|a$", "a".repeat(20), true),
        ("(a+)+b|a$", "a".repeat(30), false),
        // A pattern may not bring a memory limit of its own, whatever the text.
        ("(*LIMIT_HEAP=1000)^(a)+$", "a".repeat(60_000), false),
        ("(*LIMIT_HEAP=1000)^(a)+$", "a".to_owned(), false),
        ("(*UTF)(*LIMIT_HEAP=1000)^(a)+$", "a".to_owned(), false),
        ("(*UTF)(*LIMIT_MATCH=1000)^(a)+$", "a".to_owned(), true),
        // A recursion can end the process, so it is refused in all its forms.
        (r"^(\((?1)*\))$", "(())".to_owned(), false),
        (r"^(?:a(?R)?)", "a".to_owned(), false),
        (r"^(?<n>a(?&n)?)$", "a".to_owned(), false),
        (r"^(?<n>a(?P>n)?)$", "a".to_owned(), false),
        (r"^(a\g<1>?)$", "a".to_owned(), false),
        (r"^(a\g'1'?)$", "a".to_owned(), false),
        (r"\\(?R)?", r"\".to_owned(), false),
        // These are no recursion.
        (r"^\(?0[0-9]+\)?$", "(030)".to_owned(), true),
        (r"^\(?R\)?$", "(R)".to_owned(), true),
        (r"^[(?0-9)]+$", "(0?".to_owned(), true),
        (r"^\\g<$", r"\g<".to_owned(), true),
        // OTP does not count all the work of these. They fit a short text.
        (
            r"^(a+)-\1$",
            "a".repeat(1023) + "-" + &"a".repeat(1023),
            true,
        ),
        (
            r"^(a+)-\1$",
            "a".repeat(1024) + "-" + &"a".repeat(1024),
            false,
        ),
        (r"^\X+$", "a".repeat(2048), true),
        (r"^\X+$", "a".repeat(2049), false),
        ("(?i)^[^b]{2000}", "a".repeat(2048), true),
        ("(?i)^[^b]{2000}", "a".repeat(2049), false),
        ("^(*sr:a+)$", "a".repeat(2049), false),
        // And these it counts.
        ("(?i)^[^b,]{2000}", "a".repeat(2049), true),
        ("(?i)^[^b]{99}", "a".repeat(2049), true),
        ("^[^b]{2000}", "a".repeat(2049), true),
        ("(?i)^A+$", "a".repeat(2049), true),
        // Between square brackets and after a quote it is text.
        ("^[(*LIMIT_HEAP=1000)]+$", "(*HEAT)".to_owned(), true),
        ("(*UTF)^[(*LIMIT_HEAP=1000)]+$", "(*HEAT)".to_owned(), true),
        (
            r"^\Q(*LIMIT_HEAP=1000)",
            "(*LIMIT_HEAP=1000)".to_owned(),
            true,
        ),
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
    [M, _] = [begin
        {ok, Name, Beam} = compile:file(File, [binary, report]),
        {module, Name} = code:load_binary(Name, File, Beam), Name
    end || File <- ["aiv_json.erl", "aiv_search.erl"]],
    persistent_term:put(run, fun(_, _, Limits) -> persistent_term:put(limits, Limits), match end),
    %% What `matches` allows the engine for one pattern.
    Levels = fun(Regex) ->
        true = M:matches(<<"a">>, Regex),
        proplists:get_value(match_limit_recursion, persistent_term:get(limits))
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
        %% References, an early end and a skipped group.
        {1, <<"(a)\\1\\g{-1}">>}, {1, <<"(*ACCEPT)(a)">>},
        {2, <<"(a)\\K(b)">>}, {1, <<"a{2,3}(b){0}">>}, {1, <<"(é)\\x{e9}"/utf8>>}, {1, <<"(a)", 0, "[(]">>}],
    %% An item that has to come first counts every bracket, its own too.
    First = [
        {2, <<"(*UTF)(a)">>}, {3, <<"(*UCP)(a)[(]">>}, {2, <<"(*CR)(a)">>}, {3, <<"(*LIMIT_MATCH=5)(a)\\(">>},
        {3, <<"(*NO_JIT)(a)(?:b)">>}, {4, <<"(*UTF)(*UCP)(a)(b)">>}],
    [{Regex, true} = {Regex, Levels(Regex) =:= Allowed(N)} || {N, Regex} <- Counted ++ First],
    %% All levels together take a third of 16 MB. The engine ends the process of a
    %% match that needs more than LIMIT_HEAP, in KiB, and else reports a miss.
    Held = fun(Regex, Limits) ->
        {_, Ref} = spawn_monitor(fun() ->
            {ok, P} = re:compile([<<"(*LIMIT_HEAP=5463)">>, Regex], [unicode]),
            exit({answer, re:run(Many(<<"a">>, 60000), P, Limits)}) end),
        receive {'DOWN', Ref, _, _, {answer, Answer}} -> Answer; {'DOWN', Ref, _, _, _} -> ended end
    end,
    %% Since OTP 29.2 a level takes 24 bytes less, which is up to a sixth. The limit stays what it was,
    %% so that a pattern has the same answer everywhere. A quarter more is too much for each OTP 29.
    More = fun(Limits) -> [case L of {match_limit_recursion, N} -> {match_limit_recursion, N + N div 4};
        _ -> L end || L <- Limits] end,
    [begin
        Regex = iolist_to_binary([Start, Many(<<"|()">>, Groups - G)]),
        true = Levels(Regex) =:= Allowed(Groups),
        Limits = persistent_term:get(limits),
        {Groups, nomatch, ended} = {Groups, Held(Regex, Limits), Held(Regex, More(Limits))}
    end || {Groups, G, Start} <- [{0, 0, "^(?:a|aa)+$"}, {1, 1, "^(a)+$"}, {10, 1, "^(a)+$"}, {100, 1, "^(a)+$"}]],
    io:format("ok~n").
"#;

const SEARCH: &str = r#"#!/usr/bin/env escript
%%! -noinput +S 2:2
main([]) ->
    [M, _] = [begin
        {ok, Name, Beam} = compile:file(File, [binary, report]),
        {module, Name} = code:load_binary(Name, File, Beam), Name
    end || File <- ["aiv_json.erl", "aiv_search.erl"]],
    persistent_term:put(used, fun(Used) -> Used end),
    Copy = fun binary:copy/2,
    Explodes = <<(Copy(<<"(?:a|a)">>, 14))/binary, "[bc]">>,
    Here = fun() -> process_info(self(), [message_queue_len, links, monitors]) end,

    %% Every way to end. The caller keeps no message, no link and no monitor, and
    %% the output of this program holds no byte of a text.
    Marker = Copy(<<"MARKER">>, 10000),
    [begin
        process_flag(trap_exit, Trap),
        Before = Here(),
        [{Regex, Fits} = {Regex, M:matches(Text, Regex)} || {Fits, Text, Regex} <- [
            {true, Marker, <<"^[A-Z]+$">>}, {false, Marker, <<"^[a-z]+$">>}, {false, Marker, <<"(">>},
            {false, <<Marker/binary, 255>>, <<"^MARKER">>}, {false, Marker, <<"MARKER", 255>>},
            {false, Marker, <<"[A-Z]+[-,][A-Z]+">>}, {false, Marker, <<"(*LIMIT_HEAP=1000)^(MARKER)+$">>},
            {false, Marker, <<"^(?>(?R)?)!">>}]],
        timer:sleep(20),
        Before = Here()
    end || Trap <- [false, true]],

    %% The largest text that a service or a worker can receive. One pass over it
    %% fits. Three passes fit a text of 200,000 bytes and not this one.
    Whole = Copy(<<"a">>, 1048576),
    true = M:matches(Whole, <<"^[a-z]+$">>),
    Thrice = <<"^(?=[a-z]*$)(?=[a-z]*$)[a-z]+$">>,
    [true, false] = [M:matches(Text, Thrice) || Text <- [Copy(<<"a">>, 200000), Whole]],

    %% The same answer beside eight busy processes.
    Pair = fun() -> [M:matches(<<(Copy(<<"1">>, N))/binary, "!">>, <<"\\d+-|!$">>) || N <- [5651, 5652]] end,
    Busy = [spawn(fun Work() -> lists:sum(lists:seq(1, 1000)), Work() end) || _ <- lists:seq(1, 8)],
    [[true, false]] = lists:usort([Pair() || _ <- lists:seq(1, 10)]),
    [exit(Pid, kill) || Pid <- Busy],

    %% A search that looks made longer runs again. One that nobody looked at, or
    %% that is far over the budget, does not.
    Runs = counters:new(1, []),
    Report = fun(Text, Regex, Numbers) ->
        counters:put(Runs, 1, 0),
        persistent_term:put(used, fun(_) ->
            counters:add(Runs, 1, 1), element(counters:get(Runs, 1), Numbers) end),
        {M:matches(Text, Regex), counters:get(Runs, 1)}
    end,
    Long = <<(Copy(<<"1">>, 5000))/binary, "!">>,
    {true, 2} = Report(Long, <<"\\d+-|!$">>, {1000001, 1000000}),
    {false, 2} = Report(Long, <<"\\d+-|!$">>, {1000100, 1000001}),
    {false, 1} = Report(Long, <<"\\d+-|!$">>, {1100000}),
    {false, 1} = Report(<<"a">>, <<"a">>, {1000001}),
    %% The watch cuts a long search, which then reports nothing.
    {false, 0} = Report(Copy(<<"1">>, 65536), <<"\\d+[-,]\\d+">>, {}),
    persistent_term:put(used, fun(Used) -> Used end),

    %% The search and its watch end with a caller that somebody ends. This search
    %% alone would take about a minute.
    {ok, M, Endless} = compile:file("endless.erl", [binary, report]),
    {module, M} = code:load_binary(M, "endless.erl", Endless),
    Quiet = length(processes()),
    Caller = spawn(fun() -> M:matches(Copy(<<"a">>, 65536), Explodes) end),
    timer:sleep(100),
    {3, true} = {length(processes()) - Quiet, is_process_alive(Caller)},
    exit(Caller, kill),
    Gone = fun Gone(0) -> length(processes()) - Quiet;
        Gone(N) -> case length(processes()) of Quiet -> 0; _ -> timer:sleep(20), Gone(N - 1) end end,
    0 = Gone(100),
    io:format("ok~n").
"#;

/// Write the two modules of the binding with some calls replaced and run a
/// program that uses them. `endless.erl` starts as a copy of the first one.
fn with_binding(files: &[(&str, &[(&str, &str)])], program: &str) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("aiv_json.erl"), aiv_json::BEAM).unwrap();
    fs::write(dir.path().join("aiv_search.erl"), aiv_json::SEARCH).unwrap();
    for (name, edits) in files {
        let mut source = match *name {
            "aiv_search.erl" => aiv_json::SEARCH,
            _ => aiv_json::BEAM,
        }
        .to_owned();
        for (from, to) in *edits {
            assert_eq!(source.matches(from).count(), 1, "{from}");
            source = source.replace(from, to);
        }
        fs::write(dir.path().join(name), source).unwrap();
    }
    fs::write(dir.path().join("program.escript"), program).unwrap();
    Command::new("escript")
        .arg("program.escript")
        .current_dir(dir.path())
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap()
}

/// `matches` allows as many levels as fit in 16 MB, which depends on the groups.
/// The program reads the limit of each pattern and asks the engine what it takes.
#[test]
fn the_groups_of_a_pattern_set_a_limit_that_holds_16_mb() {
    let seen = (
        "re:run(Text, Pattern,",
        "(persistent_term:get(run))(Text, Pattern,",
    );
    let out = with_binding(&[("aiv_search.erl", &[seen])], GROUPS);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok\n");
}

/// The search runs in a process of its own. It leaves nothing behind, prints no
/// text and gives one answer however busy the machine is.
#[test]
fn a_search_ends_alone_and_with_its_caller() {
    let used = (
        "exit({Fits, Used})",
        "exit({Fits, (persistent_term:get(used))(Used)})",
    );
    let endless = ("min(1000000, 200000000000 div max(Size, 1))", "1 bsl 60");
    let out = with_binding(
        &[("aiv_search.erl", &[used]), ("endless.erl", &[endless])],
        SEARCH,
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok\n");
    assert!(out.stderr.is_empty(), "{out:?}");
}

/// Why `matches` refuses a heap limit in the pattern and a recursion. Without the
/// refusal the answer is the same, but the report of the engine prints the text.
#[test]
fn a_refused_pattern_would_print_the_text() {
    let refusal = ("        Ends -> 0;\n", "        Ends, false -> 0;\n");
    let program = r#"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    [M, _] = [begin
        {ok, Name, Beam} = compile:file(File, [binary]),
        {module, Name} = code:load_binary(Name, File, Beam), Name
    end || File <- ["aiv_json.erl", "aiv_search.erl"]],
    false = M:matches(binary:copy(<<"MARKER">>, 10000), <<"(*LIMIT_HEAP=1000)^(MARKER)+$">>),
    false = M:matches(binary:copy(<<"RECURSE\\n">>, 10000), <<"^(?>(?R)?)!">>),
    timer:sleep(500).
"#;
    let out = with_binding(&[("aiv_json.erl", &[refusal])], program);
    assert!(out.status.success(), "{out:?}");
    let printed = [out.stdout, out.stderr].concat();
    let printed = String::from_utf8_lossy(&printed);
    assert!(printed.contains("MARKERMARKER"), "{printed}");
    assert!(printed.contains("RECURSE"), "{printed}");
}
