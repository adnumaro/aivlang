//! Rules of the language that hold for every program: what a name can reach, what an
//! effect needs, which layouts are one equation, and where an error is.
mod projects;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";
const JSON: &str = "imports=['aiv/json']";
const DOMAIN: &str = "imports=['domain','aiv/console','aiv/observe']\ncalls=[]\ngrants=['Print','Trace']\n[modules.domain]\nexports=[]";

/// `policy` follows the exports of main. Other files come as pairs.
fn project(source: &str, policy: &str, others: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    let write = |file: String, text: &str| projects::write(dir.path(), &file, text);
    let policy = format!("entry='main'\n[modules.main]\nexports=['main']\n{policy}\n");
    write("aiv.toml".into(), &policy);
    write("src/main.aivl".into(), source);
    for (module, text) in others {
        write(format!("src/{module}.aivl"), text);
    }
    dir
}

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .env_remove("AIV_TRACE")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that refuses early may close its input first.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[track_caller]
fn success(out: Output) -> String {
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[track_caller]
fn accept(dir: &TempDir) -> Value {
    success(kit(dir.path(), &["check"], ""));
    serde_json::from_str(&success(kit(dir.path(), &["inspect", "--json"], ""))).unwrap()
}

#[track_caller]
fn reject(dir: &TempDir, code: &str) -> Value {
    let out = kit(dir.path(), &["check", "--json"], "");
    let main = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert!(!out.status.success(), "accepted\n{main}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(d["code"].as_str().unwrap().starts_with(code), "{main}\n{d}");
    d
}

fn place(d: &Value) -> (u64, u64) {
    (d["line"].as_u64().unwrap(), d["column"].as_u64().unwrap())
}

fn run(dir: &TempDir, input: &str) -> String {
    success(kit(dir.path(), &["run"], input))
}

#[test]
fn a_name_reaches_only_what_the_policy_authorizes() {
    let policy =
        "imports=['lib/math']\ncalls=['lib/math.add']\n[modules.'lib/math']\nexports=['add','sub']";
    let math = [("lib/math", "add a b = a + b\nsub a b = a - b\nsecret = 0\n")];
    accept(&project("main = math.add(3,4)", policy, &math));
    reject(&project("main = math.sub(3,4)", policy, &math), "A010");
    reject(&project("main = math.secret", policy, &math), "T001");
    let two = "imports=['one/math','two/math']\ncalls=['any']\n[modules.'one/math']\nexports=['add']\n[modules.'two/math']\nexports=['add']";
    let both = [("one/math", "add a b = a + b"), ("two/math", "add a b = a")];
    let d = reject(&project("main = math.add(3,4)", two, &both), "P003");
    assert_eq!(place(&d), (1, 8));
    let message = d["message"].as_str().unwrap();
    assert!(message.contains("one/math and two/math"), "{d}");
    reject(&project("other = 1", "", &[]), "A006");
}

#[test]
fn an_effect_needs_its_module_a_grant_and_a_declaration() {
    for (call, module, effect) in [
        ("print(\"hello\")", "aiv/console", "Print"),
        ("trace(7)", "aiv/observe", "Trace"),
    ] {
        let (import, grant) = (
            format!("imports=['{module}']"),
            format!("grants=['{effect}']"),
        );
        let declared = format!("main!{effect} = {call}");
        reject(&project(&declared, &grant, &[]), "");
        reject(&project(&declared, &import, &[]), "E301");
        let both = format!("{import}\n{grant}");
        reject(&project(&format!("main = {call}"), &both, &[]), "E201");
        accept(&project(&declared, &both, &[]));
    }
    // A branch that never runs still needs its effect.
    let source = "main = rows(1)\nrows n = case n\n  1 -> \"\"\n  _ -> print(\"λ\")";
    assert_eq!(place(&reject(&project(source, PRINT, &[]), "E201")), (1, 8));
    let cards = project(
        "main!Read<cards> = \"id\" |> cards.key cards.get",
        "grants=['Read<cards>']",
        &[],
    );
    assert_eq!(
        accept(&cards)["effects"]["main.main"],
        json!(["Read<cards>"])
    );
}

#[test]
fn a_misplaced_effect_list_is_refused_before_any_source_is_rewritten() {
    let source =
        "main!Print,Read<cards> = show(\"id\")\nshow key String!Print,Read<cards> = print(key)\n";
    let dir = project(
        source,
        "imports=['aiv/console']\ngrants=['Print','Read<cards>']",
        &[],
    );
    let error = reject(&dir, "P003");
    assert_eq!(place(&error), (2, 16));
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("show!Print,Read<cards> key String"),
        "{error}"
    );
    let out = kit(dir.path(), &["build"], "");
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(
        fs::read_to_string(dir.path().join("src/main.aivl")).unwrap(),
        source
    );
}

#[test]
fn a_field_that_shares_the_name_of_an_output_function_needs_no_effect() {
    let types = [("domain", "Sink(println String)\nView(console Sink)\n")];
    let source = "main = \"hello\" |> Sink View read\nread view View = view.console.println";
    let report = accept(&project(source, DOMAIN, &types));
    assert_eq!(report["effects"]["main.read"], json!([]));
}

#[test]
fn errors_point_into_the_source_as_it_was_written() {
    let dir = project(
        "main = wrong(0)\r\nwrong n = #(\"ñλ\", n + True)\r\n",
        "",
        &[],
    );
    assert_eq!(place(&reject(&dir, "T001")), (2, 23));
    let out = kit(dir.path(), &["build"], "");
    assert!(!out.status.success());
    assert!(!dir.path().join("build/main.escript").exists());
    for (arms, code, at) in [
        ("  1 -> 0", "T001", (1, 8)),
        ("  1 -> 0\r\n  _ -> True", "T001", (3, 3)),
    ] {
        let dir = project(&format!("main = case 1\r\n{arms}"), "", &[]);
        assert_eq!(place(&reject(&dir, code)), at, "{arms}");
    }
    let import = "import aiv/console as out\nmain!Print = print(\"ok\")";
    let import = project(import, PRINT, &[]);
    assert_eq!(place(&reject(&import, "P007")), (1, 1));
}

#[test]
fn text_cannot_open_a_second_definition() {
    for source in [
        "main =",
        "main split",
        "main = 1 2",
        "main = let x = 1",
        "main = 1\nmain = 2",
        "main = 1 } fn injected() { 2",
        "main = 1 } pub fn main() { 2",
        "main = 1 } const x = 1 fn hidden() { 2",
        "main = 1 } @external(erlang, \"erlang\", \"abs\") fn h() { 0",
        "main = 1\n  2",
        "main = 1\n  extra = 2",
        "main = 1\n  } fn hidden() { 2",
        "main = \"abc\ndef\"",
        "main a: = a",
        "main!Broken = 1",
        "main = 1\nSignal = Idle } pub fn hidden() { 1",
        "main = 1\nSignal = Idle\n  Other = Hidden",
        "main = 1\nSignal = Idle } type Other { Hidden",
        "main = 1\nSignal = Sample(n Int) } import other type Other { Hidden",
        "main = 1\nSignal = True | False",
        "main = case 1\n  _ -> 2 } fn hidden() { 1",
    ] {
        reject(&project(source, PRINT, &[]), "P0");
    }
}

#[test]
fn misplaced_arms_are_never_joined_into_valid_ones() {
    for source in [
        "main = case 1\n  1 -> 0\n    _ -> 1",
        "main = case 1\n  1 -> 0 | _ -> 1",
        "main = case 1\n  1 ->\n  _ -> 1",
        "main = case 1\n  1 0\n  _ -> 1",
        "main = case 1\n  _ ->",
        "main = case 1\n  0 -> 1 1 |\n  2 -> 2\n  _ -> 3",
    ] {
        reject(&project(source, "", &[]), "P0");
    }
}

/// With one case nothing but the layout says where an arm belongs, so the Kit lays it out.
#[test]
fn the_arms_of_one_case_find_their_rows() {
    for (source, rows) in [
        ("main =\n  case 1\n  _ -> 2", "main = case 1\n  _ -> 2"),
        (
            "main = case 1\n    1 -> 0\n  _ -> 1",
            "main = case 1\n  1 -> 0\n  _ -> 1",
        ),
        (
            "main = case 1\n\t1 -> 0\n\t_ -> 1",
            "main = case 1\n  1 -> 0\n  _ -> 1",
        ),
        (
            "main = case 1\n  1 -> 0 _ -> 1",
            "main = case 1\n  1 -> 0\n  _ -> 1",
        ),
        (
            "main = case 1\n  1\n    -> 0\n  _ -> 1",
            "main = case 1\n  1 -> 0\n  _ -> 1",
        ),
    ] {
        let dir = project(source, "", &[]);
        accept(&dir);
        // Without Erlang the build stops after the file.
        let mut build = Command::new(env!("CARGO_BIN_EXE_aivk"));
        let build = build.current_dir(dir.path()).arg("build").env("PATH", "");
        build.output().unwrap();
        let text = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
        assert_eq!(text, rows);
    }
}

#[test]
fn nested_cases_choose_the_same_arms_on_the_beam() {
    let source = r#"main!Print = print(each)
each = classify([], 2) <> classify([1], 0) <> classify([3, 5], 5) <> classify([3, 5], 7) <> classify([-2], 7)
classify xs n = case xs, n
  [], _ | _, 0 -> "skip"
  [x, ..rest], _ if x > 0 -> case x == n
    True -> "hit"
    False -> "." <> classify(rest, n)
  _, _ -> "miss"
"#;
    assert_eq!(
        run(&project(source, PRINT, &[]), ""),
        "skipskip.hit..skipmiss\n"
    );
}

#[test]
fn conditions_that_cannot_choose_are_refused() {
    for guard in ["True", "((False))"] {
        let dir = project(&format!("main =\n  {guard} -> 1\n  _ -> 0"), "", &[]);
        let d = reject(&dir, "P003");
        assert_eq!(d["line"], 2);
        assert!(
            d["message"].as_str().unwrap().contains("literal Boolean"),
            "{d}"
        );
    }
    let twice = "main = f(1)\nf n =\n  n > 2 && n < 9 -> 1\n  n > 2 && n < 9 -> 2\n  _ -> 0";
    let d = reject(&project(twice, "", &[]), "P003");
    assert_eq!(d["line"], 4);
    assert!(d["message"].as_str().unwrap().contains("Repeated"), "{d}");
}

#[test]
fn a_result_cannot_disappear_between_two_effects() {
    let dir = project(
        "main!Print =\n  _ = print(\"one\")\n  print(\"two\")",
        PRINT,
        &[],
    );
    assert_eq!(run(&dir, ""), "one\ntwo\n");
    let source = "main =\n  _ = Error(\"bad\")\n  0";
    reject(&project(source, "", &[]), "T004");
}

#[test]
fn a_type_beside_equations_stays_in_its_module() {
    let policy = "imports=['signals']\ncalls=['any']\n[modules.signals]\nexports=['score']";
    let signals = "Signal = Idle | Sample(name String)\nscore n Int = n\n";
    let files = [("signals", signals)];
    accept(&project("main = signals.score(1)", policy, &files));
    for source in ["main = signals.Idle", "main = f(1)\nf value Signal = 1"] {
        reject(&project(source, policy, &files), "");
    }
    // An export is a function, and the form takes no other name.
    let dir = project("main = signals.score(1)", policy, &files);
    let text = format!("entry='main'\n[modules.main]\nexports=['main']\n{policy}\n");
    let refused = projects::tried(dir.path(), &text.replace("['score']", "['score','Idle']"));
    assert_eq!(refused.unwrap_err()["code"], "U003");
}

#[test]
fn json_keys_text_and_braces_are_data() {
    let source = concat!(
        r#"main r = #{true:r@true,false:r@false,nested:#{ok:True},"#,
        r#"text:"False |> print { Error(x) }","#,
        r#"fixed:r@field,dynamic:json.get(r,r@field("")),"#,
        r#""x-y":json.get(r,"x-y"),"type":1}"#,
    );
    let input = "{\"true\":7,\"false\":false,\"field\":\"true\",\"x-y\":3}\n";
    let row: Value = serde_json::from_str(&run(&project(source, JSON, &[]), input)).unwrap();
    assert_eq!(
        row,
        json!({
            "true": 7, "false": false, "nested": {"ok": true},
            "text": "False |> print { Error(x) }",
            "fixed": "true", "dynamic": 7, "x-y": 3, "type": 1,
        })
    );
}

#[test]
fn a_trace_evaluates_once_and_shows_only_the_place_and_the_shape() {
    let source = r#"main!Print,Trace =
  value = trace(probe())
  failed = failure()
  passed = value |> Ok trace
  case failed, passed
    Error(e), Ok(v) if e == v && v == "secret" -> print("same")
    _, _ -> "miss" |> trace print
probe!Print =
  _ = print("once")
  "secret"
failure!Trace = "secret" |> Error trace
"#;
    let policy = "imports=['aiv/console','aiv/observe']\ngrants=['Print','Trace']";
    let dir = project(source, policy, &[]);
    assert_eq!(run(&dir, ""), "once\nsame\n");
    let traced = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir.path())
        .arg("run")
        .env("ERL_FLAGS", "+S 1")
        .env("AIV_TRACE", "1")
        .output()
        .unwrap();
    assert!(traced.status.success(), "{traced:?}");
    assert_eq!(traced.stdout, b"once\nsame\n");
    let log = String::from_utf8(traced.stderr).unwrap();
    assert!(!log.contains("secret"), "{log}");
    let events: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let shapes: Vec<_> = events.iter().map(|event| &event["shape"]).collect();
    assert_eq!(shapes, ["value", "error", "ok"]);
    let sites: Vec<_> = events.iter().map(|e| e["site"].as_str().unwrap()).collect();
    let owner = |site: &str| site.split('@').next().unwrap().to_owned();
    let owners: Vec<_> = sites.iter().map(|site| owner(site)).collect();
    assert_eq!(owners, ["main.main", "main.failure", "main.main"]);
}

#[test]
fn an_input_contract_and_an_annotation_do_not_repeat_each_other() {
    let types = [(
        "domain",
        "Problem(field String, reason String)\nFault(field String, reason String)\n",
    )];
    let source = "main = explain(Problem(field: \"user\", reason: \"empty\"))\nexplain problem Problem = problem.reason";
    let bare = source.replace(" Problem =", " =");
    let policy = DOMAIN.to_owned() + "\n[inputs]\n'main.explain'=['problem:domain.Problem']";
    accept(&project(source, DOMAIN, &types));
    accept(&project(source, &policy, &types));
    let other = source.replace("problem Problem", "problem Fault");
    reject(&project(&other, &policy, &types), "P007");
    accept(&project(&bare, &policy, &types));
    let fault = bare.replace("Problem(", "Fault(");
    reject(&project(&fault, &policy, &types), "T001");
}

#[test]
fn fill_lays_out_every_shape_of_a_body() {
    let original = "before = 1\nmain = True\nafter = False\n";
    let dir = project(original, "", &[]);
    let path = dir.path().join("src/main.aivl");
    for (reply, expected) in [
        (
            "n = 2\nn > 0 -> True\n_ -> False\n",
            "\n  n = 2\n  n > 0 -> True\n  _ -> False",
        ),
        ("True", " True"),
        (
            "2 == 0 -> False\n_ -> True",
            "\n  2 == 0 -> False\n  _ -> True",
        ),
        (
            "case 2\n  0 -> False\n  _ -> True",
            " case 2\n  0 -> False\n  _ -> True",
        ),
        (
            "ok = case 2\n  0 -> False\n  _ -> True\nok",
            "\n  ok = case 2\n    0 -> False\n    _ -> True\n  ok",
        ),
        ("True", " True"),
    ] {
        let output = success(kit(dir.path(), &["fill", "main.main", "--emit"], reply));
        let after = format!("before = 1\nmain ={expected}\nafter = False\n");
        assert_eq!(output, after, "{reply}");
        fs::write(&path, output).unwrap();
    }
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn an_edit_is_checked_with_the_project_and_never_written() {
    let source = "main = True\n";
    let dir = project(source, "", &[]);
    let ticket = success(kit(dir.path(), &["ticket", "main.main"], ""));
    let ticket: Value = serde_json::from_str(&ticket).unwrap();
    let refused = |out: Output| {
        assert!(!out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stderr).unwrap()
    };
    refused(kit(dir.path(), &["fill", "main.main"], "falsey"));
    let batch = json!([{"operation":"main.main","base":ticket["base"],"body":"case 0 { 0 -> }"}]);
    let args = ["compose", "--allow", "main.main"];
    let d = refused(kit(dir.path(), &args, &batch.to_string()));
    assert!(d["code"].as_str().unwrap().starts_with("P0"), "{d}");
    let emitted = kit(dir.path(), &["fill", "main.main", "--emit"], "False");
    assert_eq!(success(emitted), "main = False\n");
    let main = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert_eq!(main, source);
    assert!(!dir.path().join("build").exists());
}
