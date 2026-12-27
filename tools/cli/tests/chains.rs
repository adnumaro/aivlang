//! Compact equation chains use the same checked calls as nested expressions.
mod projects;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use tempfile::TempDir;

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";
const SUM: &str = r#"main!Print = [1,2],0 |> sum label print
sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(rest,total+x)
label n =
  n == 3 -> "three"
  _ -> "wrong""#;

const CARD: &str = "main->String!Print
Body only. A declaration without parameters is a value. With effects write ().
name,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.
print(String)->String
label(Int)->String
sum(List(Int),Int)->Int
";

fn project(source: &str, policy: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    projects::modules(&dir.path(), &format!("entry='main'\n[modules.main]\nexports=['main']\n{policy}\n"));
    dir
}

fn kit(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.current_dir(dir.path()).env("ERL_FLAGS", "+S 1");
    cmd
}

fn report(dir: &TempDir, args: &[&str]) -> Value {
    let out = kit(dir).args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn run(source: &str, expected: &str) {
    let out = kit(&project(source, PRINT)).arg("run").output().unwrap();
    assert!(out.status.success(), "{source}: {out:?}");
    assert_eq!(out.stdout, expected.as_bytes());
}

fn reject(source: &str, policy: &str, code: &str) -> Value {
    reject_project(&project(source, policy), code)
}

fn reject_project(dir: &TempDir, code: &str) -> Value {
    let out = kit(dir).args(["check", "--json"]).output().unwrap();
    let source = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source}: {out:?}"
    );
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source}: {d}");
    d
}

/// What `build` leaves in the file. The Kit accepts the program, and without Erlang the
/// build stops after the file.
#[track_caller]
fn corrected(dir: &TempDir) -> String {
    let kit = |command: &str| {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        let kit = kit.arg(command).arg(dir.path()).env("PATH", "");
        kit.output().unwrap()
    };
    let out = kit("check");
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    kit("build");
    fs::read_to_string(dir.path().join("src/main.aivl")).unwrap()
}

#[test]
fn list_and_seed_feed_sum_then_label_and_print() {
    run(SUM, "three\n");
    let card = report(&project(SUM, PRINT), &["describe", "main.main", "--json"]);
    assert_eq!(card["inferred"]["returns"], "String");
    assert_eq!(card["inferred"]["effects"], json!(["Print"]));
    assert_eq!(
        card["inferred"]["calls"],
        json!(["main.label", "main.sum", "print"])
    );
}

#[test]
fn fixed_arguments_follow_the_previous_value_in_source_order() {
    run(
        r#"main!Print = 1 |> inc add(2) affine(3,-1) check(0.5,-0.5,True,False) print
inc n = n+1
add a b = a+b
affine n factor offset = n*factor + offset
check n high low enabled hidden =
  n == 11 && high == 0.5 && low == -0.5 && enabled && !hidden -> "ok"
  _ -> "wrong""#,
        "ok\n",
    );
    run(
        r#"main!Print = emit("!")
emit suffix!Print = "ab" |> double wrap("[","]") append(suffix) print
double text = text <> text
wrap text left right = left <> text <> right
append text suffix = text <> suffix"#,
        "[abab]!\n",
    );
}

#[test]
fn fixed_arguments_have_one_spelling_and_a_complete_source_span() {
    let program = |body: &str| format!("main = {body}\ninc n = n+1\nadd a b = a+b");
    for body in ["1,2 |> add inc", "1 |> inc add(2)", "1 |> inc add(2) inc"] {
        let source = program(body);
        let dir = project(&source, "");
        let focus = report(&dir, &["focus", "main.main"]);
        assert_eq!(focus["source"], format!("main = {body}"));
    }
    for body in [
        "add(inc(1),(2))",
        "inc(1),((2)) |> add inc",
        "1 |> inc add(1+1)",
        "1 |> inc add(inc(1))",
        "1 |> inc add((2))",
        "1 |> inc add([2])",
        "1 |> inc add(Nil)",
        "1 |> inc add(row.value)",
        "1 |> inc add(b:2)",
        "1 |> inc add(2)inc",
    ] {
        reject(&program(body), "", "P007");
    }
    for (body, chain) in [
        ("1 |> add(2) inc", "1, 2 |> add inc"),
        ("add(inc(1),2)", "1 |> inc add(2)"),
        ("inc(1),2 |> add inc", "1 |> inc add(2) inc"),
        ("(inc(1)),2 |> add inc", "1 |> inc add(2) inc"),
        ("add(inc(1),-2)", "1 |> inc add(-2)"),
        ("1 |> inc add(2,)", "1 |> inc add(2)"),
        ("1 |> inc add (2)", "1 |> inc add(2)"),
        // `_` stands for the value that the stage receives anyway.
        ("1 |> inc add(_,2)", "1 |> inc add(2)"),
        ("1 |> inc(_) inc", "1 |> inc inc"),
        ("(1 |> inc inc)", "1 |> inc inc"),
    ] {
        assert_eq!(corrected(&project(&program(body), "")), program(chain));
    }
    for body in [
        "1 |> inc add()",
        "1 |> inc add(\"2\")",
        "1 |> inc add(-2.0)",
        "1 |> inc add(2,3)",
        "1 |> inc inc(2)",
    ] {
        reject(&program(body), "", "T001");
    }
}

#[test]
fn equivalent_nested_and_mixed_spellings_become_one_chain() {
    let chain = "[1,2],0 |> sum label print";
    let program = |body: &str| format!("{}\nkeep n = n", SUM.replace(chain, body));
    for (alternative, chain) in [
        ("print(label(sum([1,2],0)))", chain),
        ("print((label((sum([1,2],0)))))", chain),
        ("sum([1,2],0) |> label print", chain),
        (
            "sum([1,2],0) |> keep label print",
            "[1,2],0 |> sum keep label print",
        ),
        ("[1,2],0 |> sum |> label print", chain),
        ("[1,2],0 |> sum label console.println", chain),
    ] {
        let dir = project(&program(alternative), PRINT);
        assert_eq!(corrected(&dir), program(chain));
    }
    reject(&program("print([1,2],0 |> sum label)"), PRINT, "P007");
}

#[test]
fn scoped_edits_keep_the_whole_equation_and_neighboring_sources() {
    let compact = "[1,2],0 |> sum label print";
    let other = "[1],2 |> sum label print";
    for (before, after) in [(compact, other), (other, compact)] {
        let source = SUM.replace(compact, before);
        let dir = project(&source, PRINT);
        let focus = report(&dir, &["focus", "main.main"]);
        assert_eq!(focus["source"], source.lines().next().unwrap());
        let ticket = report(&dir, &["ticket", "main.main"]);
        assert_eq!(ticket["markdown"], CARD);
        let mut child = kit(&dir)
            .args(["fill", "main.main", "--emit"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(after.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, SUM.replace(compact, after).as_bytes());
        assert_eq!(
            fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
            source
        );
    }
}

#[test]
fn arguments_and_stages_run_once_in_order() {
    run(
        r#"main!Print = probe("first","a"),probe("second","b") |> join mark(">") print
probe label value!Print =
  _ = print(label)
  value
join a b!Print =
  _ = print("join")
  a <> b
mark text prefix!Print =
  _ = print("mark")
  decorate(prefix <> text)
decorate text = text |> bang wrap
bang text = text <> "!"
wrap text = "[" <> text <> "]""#,
        "first\nsecond\njoin\nmark\n[>ab!]\n",
    );
}

#[test]
fn types_and_arity_are_checked_at_each_call() {
    for (body, column) in [
        ("1,2 |> inc show", 21),
        ("1 |> inc add", 23),
        (r#""a",2 |> add show"#, 14),
        ("1 |> show inc", 24),
        ("1 |> inc inc print", 27),
        ("1 |> inc missing", 23),
    ] {
        let source =
            format!("main!Print = {body}\ninc n = n+1\nadd a b = a+b\nshow _n Int = \"ok\"");
        let d = reject(&source, PRINT, "T001");
        assert_eq!(d["column"], column, "{body}: {d}");
    }
}

#[test]
fn stages_require_import_grant_and_declared_effects() {
    let source = "main!Print = \"ok\" |> keep keep print\nkeep s = s";
    reject(source, "grants=['Print']", "A002");
    reject(source, "imports=['aiv/console']", "E301");
    let d = reject(&source.replace("!Print", ""), PRINT, "E201");
    assert_eq!(d["column"], 26);
    let d = reject(
        "main = 1 |> inc emit\ninc n = n+1\nemit _n!Print = print(\"value\")",
        PRINT,
        "E201",
    );
    assert_eq!(d["column"], 17);
}

#[test]
fn a_qualified_stage_still_needs_call_permission() {
    for stage in ["math.double", "math.scale(2)"] {
        let dir = project(
            &format!("main = 1 |> inc {stage}\ninc n = n+1"),
            "imports=['math']\ncalls=[]\n[modules.math]\nexports=['double','scale']",
        );
        fs::write(
            dir.path().join("src/math.aivl"),
            "double n = n*2\nscale n factor = n*factor",
        )
        .unwrap();
        let d = reject_project(&dir, "A010");
        assert_eq!(d["column"], 17);
    }
}

#[test]
fn reject_ambiguous_chains_and_point_to_the_malformed_stage() {
    for body in [
        "|> add inc",
        "1,2 |>",
        ",2 |> add inc",
        "1, |> add inc",
        "1,,2 |> add inc",
        "1,_ |> add inc",
        "a:1,2 |> add inc",
        "1 |> inc add(2,_)",
        "(inc)(1) |> inc inc",
        "inc(1 |> inc inc)",
        "[1 |> inc inc]",
        "True -> 1 |> inc inc\n  _ -> 0",
        "1 |> inc inc + 2",
        "1 |> inc\n  inc",
    ] {
        reject(&chained(body), PRINT, "P007");
    }
    for (body, chain) in [
        ("1 |> inc inc |> inc", "1 |> inc inc inc"),
        ("1 |> inc", "inc(1)"),
        ("1,2 |> add", "add(1,2)"),
        ("1 |> inc inc()", "1 |> inc inc"),
        ("inc(1) |> inc inc", "1 |> inc inc inc"),
        ("((inc(1))) |> inc inc", "1 |> inc inc inc"),
        ("add(1,2) |> inc inc", "1,2 |> add inc inc"),
        ("1,2 |> add inc ~e", "1,2 |> add inc Error"),
    ] {
        let dir = project(&chained(body), PRINT);
        assert_eq!(corrected(&dir), chained(chain));
    }
    // The rows are Aiv now, and what is left is of their author.
    reject(&chained("1 |> inc(2) inc"), PRINT, "T001");
    reject(&chained("math.inc(1) |> inc inc"), PRINT, "T001");
    reject(&chained("1 |> inc inc~p"), PRINT, "T001");
    reject(&chained("1 |> inc ~p"), PRINT, "E201");
    reject(&chained("1,2 |> add inc ~t"), PRINT, "A002");
    let d = reject("keep s = s\r\nmain = \"λ\" |> keep keep 2", PRINT, "P007");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 25);
}

fn chained(body: &str) -> String {
    format!("main = {body}\ninc n = n+1\nadd a b = a+b")
}

#[test]
fn nullary_producers_and_literal_text_are_inputs() {
    run(
        r#"main!Print = pair |> wrap bang print
pair = "a, |> ~p"
bang text = text <> "!"
wrap s = "[" <> s <> "]""#,
        "[a, |> ~p]!\n",
    );
    let qualified = "main!Print = \"ok\" |> keep console.println\nkeep s = s";
    assert_eq!(
        corrected(&project(qualified, PRINT)),
        qualified.replace("console.println", "print")
    );
}
