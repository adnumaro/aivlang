//! Independent, offline black-box comparisons. See bench/edition5/acceptance.md.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

const CONSOLE: &str = "exports=['main']\nimports=['aiv/console']\ngrants=['Print']";
const DOMAIN: &str = "Seat(name String)\nGate(name String)\n";
const BOARD: &str = r#"board town gate = town <> " at " <> gate"#;
const OWNER: &str = r#"owner seat = case seat
  Free -> "available"
  Held(name) -> name"#;
const FLOW: &str = r#"main!Print =
  rows = flow.run([1,1],0,key,gate,add,show,flow.Codes(0,11,12))
  verify(rows)
key _x = "a"
gate _state event = flow.Change(event,0)
add state event _version = Ok(state + event)
show stock revision status = #(stock,revision,status)
verify rows!Print = case rows
  [#(1,1,0),#(1,1,0)] -> ~p"expected"
  _ -> ~p"unexpected""#;

struct App(TempDir);

impl App {
    fn new(src: &str, policy: &str) -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        fs::write(
            project.0.path().join("aiv.toml"),
            format!("entry='main'\n[modules.main]\n{policy}\n"),
        )
        .unwrap();
        project.module("main", src)
    }

    fn module(self, name: &str, src: &str) -> Self {
        let file = self.0.path().join(format!("src/{name}.aivl"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("{src}\n")).unwrap();
        self
    }

    fn command(&self, args: &[&str], body: &str) -> Output {
        let root = self.0.path();
        let snapshot = || {
            (
                fs::read(root.join("aiv.toml")).unwrap(),
                fs::read(root.join("src/main.aivl")).unwrap(),
            )
        };
        let baseline = snapshot();
        let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .current_dir(root)
            .env("ERL_FLAGS", "+S 1")
            .env_remove("AIV_TRACE")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(snapshot(), baseline, "{args:?} mutated user files");
        out
    }

    #[track_caller]
    fn run(&self, expected: &str) {
        let out = self.command(&["run"], "");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, format!("{expected}\n").as_bytes());
    }

    #[track_caller]
    fn reject(&self, code: &str, line: u64) -> Value {
        let issue = diagnostic(self.command(&["check", "--json"], ""), code);
        assert_eq!(issue["file"], "src/main.aivl", "{issue}");
        assert_eq!(issue["line"], line, "{issue}");
        assert!(issue["column"].as_u64().unwrap() > 0, "{issue}");
        issue
    }
}

fn console(source: &str) -> App {
    App::new(source, CONSOLE)
}

#[track_caller]
fn diagnostic(out: Output, code: &str) -> Value {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    assert_eq!(issue["ok"], false, "{issue}");
    issue
}

#[test]
fn an_old_spelling_runs_as_the_same_program() {
    for (now, before, expected) in [
        (
            "main!Print = print(ready)\nready = \"All aboard\"".to_string(),
            "main!Print = ~p(ready())\nready = \"All aboard\"".to_string(),
            "All aboard",
        ),
        (
            "main!Print =\n  s = \"Aiv\"\n  print(s)".to_string(),
            "main!Print =\n  s = \"Aiv\"\n  ~p(s)".to_string(),
            "Aiv",
        ),
        (
            r#"main!Print = print("Hello, " <> "Aiv!")"#.to_string(),
            r#"main!Print = ~p("Hello, " <> "Aiv!")"#.to_string(),
            "Hello, Aiv!",
        ),
        (
            format!("main!Print = \"Lima\",\"B2\" |> board print\n{BOARD}"),
            format!("main!Print = ~p(board(\"Lima\",\"B2\"))\n{BOARD}"),
            "Lima at B2",
        ),
        (
            format!(
                "Seat = Free | Held(String)\nmain!Print = \"Ada\" |> Held owner print\n{OWNER}"
            ),
            format!("Seat = Free | Held(String)\nmain!Print = ~p(owner(Held(\"Ada\")))\n{OWNER}"),
            "Ada",
        ),
    ] {
        console(&now).run(expected);
        console(&before).run(expected);
    }
}

#[test]
fn interpolation_is_distinct_from_grouping_and_plain_literal_data() {
    console(r#"main!Print = print("Aiv")"#).run("Aiv");
    console(r#"main!Print = print(f"Ticket $$5")"#).run("Ticket $5");
    console("main!Print =\n  s = \"Aiv\"\n  print(f\"$s\" <> \"!\")").run("Aiv!");
    console("main!Print = print(\"ready() |> Held ~p ::String\")\nready = \"changed\"")
        .run("ready() |> Held ~p ::String");
    // Only f"..." interpolates. A plain String keeps its dollar.
    console(r#"main!Print = print("Ticket $5")"#).run("Ticket $5");
    console(r#"main!Print = print(f"Ticket $5")"#).reject("P004", 1);
    console("main!Print =\n  s = \"Aiv\"\n  print(f\"$s\")").run("Aiv");
}

#[test]
fn a_named_binding_prints_the_string_and_a_terminal_print_returns_it() {
    let direct = "main!Print =\n  s = \"Aiv\" |> print";
    console(direct).run("Aiv");
    console("main!Print =\n  s = \"Aiv\"\n  print(s)").run("Aiv");
    console("main!Print =\n  s = \"Aiv\"").reject("P007", 2);
    console(
        r#"main!Print = case emit()
  "Aiv" -> print("finished")
  _ -> print("lost")
emit!Print =
  s = "Aiv" |> print"#,
    )
    .run("Aiv\nfinished");
}

#[test]
fn direct_print_binds_once_after_evaluating_the_outer_name() {
    for binding in [
        "s = s() <> \"iv\" |> print",
        "s = s() <> \"iv\"\n  _ = print(s)",
    ] {
        let source = format!(
            r#"main!Print =
  {binding}
  print(s <> "!")
s!Print =
  _ = print("once")
  "A""#
        );
        console(&source).run("once\nAiv\nAiv!");
    }
    console(
        r#"main!Print =
  s = "A"
  s = s <> "iv" |> print
  t = s <> "!" |> print
  print(t <> "?")"#,
    )
    .run("Aiv\nAiv!\nAiv!?");
    console("main!Print =\n  s = s |> print").reject("T001", 2);
}

#[test]
fn a_binding_print_preserves_type_and_authority_checks_at_the_word() {
    let source = "main!Print =\n  s = \"Aiv\" |> print";
    for (app, code) in [
        (console(&source.replace("!Print", "")), "E201"),
        (App::new(source, &CONSOLE.replace("'Print'", "")), "E301"),
        (
            App::new(source, &CONSOLE.replace("'aiv/console'", "")),
            "A002",
        ),
    ] {
        let issue = app.reject(code, 2);
        assert_eq!(issue["column"], 16, "{issue}");
    }
    console("main!Print =\n  s = True |> print").reject("T001", 2);
    console("main!Print =\n  _ = \"Aiv\" |> print").reject("P007", 2);
    console("main!Print = \"Aiv\" |> print").run("Aiv");
}

#[test]
fn a_named_transformation_still_binds_the_result_of_the_whole_chain() {
    let chain = r#"main!Print =
  s = "Aiv" |> decorate print
  next(s)
decorate x = x <> "!"
next value!Print = case value
  "Aiv!" -> print("finished")
  _ -> print("lost")"#;
    console(chain).run("Aiv!\nfinished");
    console(&chain.replace("next(s)", "print(s)")).run("Aiv!\nAiv!");
}

#[test]
fn only_resolved_nullaries_in_value_position_are_called() {
    for source in [
        "main!Print =\n  ready = \"local\"\n  print(ready)",
        "main!Print = show(\"local\")\nshow ready!Print = print(ready)",
    ] {
        console(&format!("{source}\nready = \"global\"")).run("local");
    }
    // In a pattern the same name could pass for a comparison.
    let seat = "Seat = Held(String) | Free\nmain!Print = \"local\" |> Held show\nshow seat!Print = case seat\n  Held(ready) -> print(ready)\n  Free -> print(\"free\")";
    console(&format!("{seat}\nready = \"global\"")).reject("P012", 4);
    console(
        "main!Print = print(ready() <> \"!\")\nready!Print =\n  _ = print(\"first\")\n  \"second\"",
    )
    .run("first\nsecond!");
    console("main!Print = print(ready)\nready value = value").reject("T001", 1);
    console("main!Print = \"input\" |> ready print\nready = \"value\"").reject("T001", 1);
    console("main = ready\nready name = name").reject("E203", 1);
    console("main!Print = print(ready())\nready = \"yes\"").run("yes");
    // Every use of a declaration with effects acts again, so it keeps ().
    let act = "act!Print = print(\"act\")";
    console(&format!("main!Print =\n  _ = act()\n  act()\n{act}")).run("act\nact");
    console(&format!("main!Print = act\n{act}")).run("act");
    console(&format!("main!Print =\n  _ = act\n  act()\n{act}")).run("act\nact");
}

#[test]
fn each_source_runs_once_in_order_before_the_pipe() {
    let order = r#"from!Print =
  _ = print("one")
  "Lima"
to!Print =
  _ = print("two")
  "A""#;
    let src = format!("main!Print = from(),to() |> board print\n{order}\n{BOARD}");
    console(&src).run("one\ntwo\nLima at A");
}

#[test]
fn a_field_projection_keeps_the_private_producer_in_the_emitted_module() {
    let policy = "exports=['main']\nimports=['aiv/console','domain']\ngrants=['Print']\n[modules.domain]\nexports=[]";
    let src = "main!Print = print(ready.name)\nready = Seat(\"local\")";
    App::new(src, policy).module("domain", DOMAIN).run("local");
    let src = "main = ready().name\nready!Print =\n  _ = print(\"effect\")\n  Seat(\"local\")";
    App::new(src, policy)
        .module("domain", DOMAIN)
        .reject("E201", 1);
}

#[test]
fn module_resolution_must_precede_implicit_invocation() {
    let calls = "exports=['main']\nimports=['aiv/console','port']\ngrants=['Print']\n[modules.port]\nexports=['ready']";
    App::new("main!Print = print(port.ready)\nready = \"local\"", calls)
        .module("port", "ready = \"remote\"")
        .run("remote");
    let ambiguous = calls
        .replace(",'port'", ",'west/port','east/port'")
        .replace(
            "[modules.port]",
            "[modules.\"west/port\"]\nexports=['ready']\n[modules.\"east/port\"]",
        );
    App::new("main!Print = print(port.ready)", &ambiguous)
        .module("west/port", "ready = \"west\"")
        .module("east/port", "ready = \"east\"")
        .reject("P003", 1);
}

#[test]
fn annotations_resolve_records_without_weakening_nominal_types() {
    let policy = "exports=['main','label']\nimports=['aiv/console','domain']\ngrants=['Print']\n[modules.domain]\nexports=[]";
    let program = |ty: &str| {
        format!(
            "main!Print =\n  seat = Seat(\"A\")\n  seat |> label print\nlabel seat{ty} = seat.name\nname = \"other\""
        )
    };
    let app = |ty: &str, manifest: &str| App::new(&program(ty), manifest).module("domain", DOMAIN);
    app(" Seat", policy).run("A");
    app(" Gate", policy).reject("T001", 3);
    for spelled in [":Seat", "::Seat", " domain.Seat"] {
        app(spelled, policy).run("A");
    }
    app(":Gate", policy).reject("T001", 3);
    let inputs = format!("{policy}\n[inputs]\n\"main.label\"=['seat:domain.Seat']");
    app("", &inputs).run("A");
    // The contract says it already.
    app(" Seat", &inputs).run("A");
    app(" Gate", &inputs).reject("P007", 4);
    let explicit = BOARD.replace("town gate", "town String gate String");
    // <> already says that both are String.
    console(&format!(
        "main!Print = \"Lima\",\"B2\" |> board print\n{explicit}"
    ))
    .run("Lima at B2");
}

#[test]
fn callbacks_cannot_import_authority_from_the_caller() {
    let policy = CONSOLE.replace("'aiv/console'", "'aiv/console','aiv/flow'");
    let impure = FLOW.replace(
        "key _x = \"a\"",
        "key _x!Print =\n  _ = ~p\"side effect\"\n  \"a\"",
    );
    // The three codes have names, and no constructor needs its module.
    let named = |source: &str| {
        source
            .replace(
                "flow.Codes(0,11,12)",
                "Codes(success: 0, conflict: 11, stale: 12)",
            )
            .replace("flow.Change", "Change")
            .replace("~p\"expected\"", "print(\"expected\")")
            .replace("~p\"unexpected\"", "print(\"unexpected\")")
            .replace("~p\"side effect\"", "print(\"side effect\")")
    };
    let (flow, five) = (named(FLOW), named(&impure));
    App::new(&flow, &policy).run("expected");
    App::new(&flow.replace("key _x =", "key ="), &policy).reject("T001", 2);
    App::new(&five, &policy).reject("E207", 2);
    App::new(
        "main = invoke(inc,1)\ninvoke f x = f(x)\ninc x = x+1",
        CONSOLE,
    )
    .reject("E203", 2);
    let proxy = flow.replace(
        "key _x = \"a\"",
        "key _x!Print = ready()\nready!Print =\n  _ = print(\"effect\")\n  \"a\"",
    );
    App::new(&proxy, &policy).reject("E207", 2);
    App::new(&proxy.replace("key _x!Print", "key _x"), &policy).reject("E207", 2);
    let missing = CONSOLE.replace("grants=['Print']", "grants=[]");
    App::new("main!Print = print(ready)\nready = \"ok\"", &missing).reject("E301", 1);
    console("main = print(ready)\nready = \"ok\"").reject("E201", 1);
    console("main = ready()\nready!Print = print(\"side effect\")").reject("E201", 1);
}

#[test]
fn a_bad_stage_fails_at_the_original_source_without_output() {
    let source = format!("main!Print = \"λ\",True |> board print\n{BOARD}");
    let app = console(&source);
    let issue = app.reject("T001", 1);
    assert_eq!(issue["column"], 18, "{issue}");
    let out = app.command(&["build"], "");
    assert!(!out.status.success());
    assert!(!app.0.path().join("build/main.escript").exists());
    for call in [
        "\"Lima\",\"B2\" |> board |> print",
        "\"Lima\",\"B2\" |> board() print",
        "print(board(\"Lima\",\"B2\"))",
    ] {
        console(&format!("main!Print = {call}\n{BOARD}")).run("Lima at B2");
    }
}

#[test]
fn checked_replacements_keep_the_syntax_and_the_authority() {
    let source = "main!Print = print(\"before\")\nready = \"fresh\"";
    let app = console(source);
    let output = app.command(&["fill", "main.main", "--emit"], "print(ready)");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"main!Print = print(ready)\nready = \"fresh\"\n"
    );
    let ticket = app.command(&["ticket", "main.main"], "");
    assert!(ticket.status.success(), "{ticket:?}");
    let card: Value = serde_json::from_slice(&ticket.stdout).unwrap();
    let compose = |body: &str| {
        let batch = json!([{"operation":"main.main","base":card["base"],"body":body}]);
        app.command(&["compose", "--allow", "main.main"], &batch.to_string())
    };
    // The module that comes out holds the corrected body.
    let out = compose("~p(ready())");
    assert!(out.status.success(), "{out:?}");
    let modules: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        modules["modules"]["main"],
        "main!Print = print(ready)\nready = \"fresh\"\n"
    );
    diagnostic(compose("todo"), "P003");
    assert!(!app.0.path().join("build").exists());
}
