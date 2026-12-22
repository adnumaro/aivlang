//! Independent, offline template checks with temporary projects and local OTP.
//! The oracle is in bench/edition5/templates-acceptance.md.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";
const PURE: &str = "imports=[]\ngrants=[]";
const JSON: &str = "imports=['aiv/json']\ngrants=[]";
const NAMED: &str = r#"main!Print =
  let other = "otra"
  let expresion = "expresión" |> f"$other forma de $0" print
  print(expresion)"#;
const POSITIONS: &str = r#""text", #("tupla", 8), 3 |> f"Reordenando posiciones:  posición 1 dentro de la tupla $1.1:d  | variable 3: $2:d | variable 1: $0" print"#;
const EXPECTED: &str =
    "Reordenando posiciones:  posición 1 dentro de la tupla 8  | variable 3: 3 | variable 1: text";

struct App(TempDir);

impl App {
    fn new(edition: u8, src: &str, policy: &str) -> Self {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.aivl"), format!("{src}\n")).unwrap();
        fs::write(
            root.join("aiv.toml"),
            format!(
                "edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\n{policy}\n"
            ),
        )
        .unwrap();
        Self(project)
    }

    fn command(&self, args: &[&str], input: &str) -> Output {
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
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(snapshot(), baseline, "{args:?} mutated user files");
        out
    }

    #[track_caller]
    fn run(&self, input: &str) -> String {
        let out = self.command(&["run"], input);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    #[track_caller]
    fn reject(&self, codes: &[&str], line: u64) -> Value {
        let out = self.command(&["check", "--json"], "");
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(issue["ok"], false, "{issue}");
        assert!(codes.contains(&issue["code"].as_str().unwrap()), "{issue}");
        assert_eq!(issue["file"], "src/main.aivl", "{issue}");
        assert_eq!(issue["line"], line, "{issue}");
        assert!(issue["column"].as_u64().unwrap() > 0, "{issue}");
        assert!(!issue["message"].as_str().unwrap().is_empty(), "{issue}");
        assert!(!self.0.path().join("build/main.escript").exists());
        issue
    }
}

fn console(src: &str) -> App {
    App::new(5, src, PRINT)
}

#[test]
fn the_two_requested_programs_match_the_exact_utf8_lines() {
    assert_eq!(
        console(NAMED).run(""),
        "otra forma de expresión\notra forma de expresión\n"
    );
    let printed = format!("main!Print = {POSITIONS}");
    assert_eq!(console(&printed).run(""), format!("{EXPECTED}\n"));
    App::new(4, NAMED, PRINT).reject(&["P007"], 3);
    App::new(4, &printed, PRINT).reject(&["P007"], 1);
}

#[test]
fn a_pure_template_yields_a_reusable_string_without_a_console() {
    let template = POSITIONS.strip_suffix(" print").unwrap();
    let source = format!("main = {template}");
    let out = App::new(5, &source, PURE).command(&["check", "--json"], "");
    assert!(out.status.success(), "{out:?}");
    App::new(4, &source, PURE).reject(&["P007"], 1);
    let source = format!("main!Print =\n  let result = {template}\n  print(result <> result)");
    assert_eq!(console(&source).run(""), format!("{EXPECTED}{EXPECTED}\n"));
}

#[test]
fn a_reordered_template_evaluates_each_producer_once_in_source_order() {
    let src = r#"main!Print = first(),second() |> f"$1:d $0 $1:d $0" print
first!Print =
  let _ = print("first")
  "A"
second!Print =
  let _ = print("second")
  8"#;
    let expected = "first\nsecond\n8 A 8 A\n";
    assert_eq!(console(src).run(""), expected);
    let pure = src.replace(
        r#"main!Print = first(),second() |> f"$1:d $0 $1:d $0" print"#,
        "main!Print =\n  let s = first(),second() |> f\"$1:d $0 $1:d $0\"\n  print(s)",
    );
    assert_eq!(console(&pure).run(""), expected);
}

#[test]
fn the_binding_holds_the_printed_text_and_lexical_names_shadow_globals() {
    let src = r#"main!Print =
  let owner = "local"
  let title = title() <> "!" |> f"$owner [$0] $0" print
  print(title <> "?")
owner = "global"
title!Print =
  let _ = print("once")
  "Board""#;
    assert_eq!(
        console(src).run(""),
        "once\nlocal [Board!] Board!\nlocal [Board!] Board!?\n"
    );
    console(&src.replace("$owner", "$absent")).reject(&["T001"], 3);
}

#[test]
fn an_offline_worker_never_reinterprets_dollars_or_source_in_a_title() {
    let worker = r#"main req =
  let label = req@title("")
  let n = req@count(0)
  let summary = label,n |> f"$0 ($1:d) $$0"
  #{label:label,summary:summary}"#;
    let titles = [
        "Opening scene",
        "$1 \"$0\" $$ $title \\$0 \n <> print(\"data\")",
        "é 🛤 \\ $999999.0 $0.1:d",
    ];
    let mut input = String::new();
    let mut expected = Vec::new();
    for (label, count) in titles.into_iter().zip([3, -8, 0]) {
        input.push_str(&format!("{}\n", json!({"title":label,"count":count})));
        expected.push(json!({"label":label,"summary":format!("{label} ({count}) $0")}));
    }
    let out = App::new(5, worker, JSON).run(&input);
    let replies: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies, expected);
}

#[test]
fn a_template_cannot_grant_authority_or_suppress_effects() {
    let printed = format!("main!Print = {POSITIONS}");
    for (app, code) in [
        (
            App::new(5, &printed, "imports=[]\ngrants=['Print']"),
            "A002",
        ),
        (
            App::new(5, &printed, "imports=['aiv/console']\ngrants=[]"),
            "E301",
        ),
        (console(&printed.replace("!Print", "")), "E201"),
    ] {
        app.reject(&[code], 1);
    }
    console(
        "main = producer |> f\"value $0\"\nproducer!Print =\n  let _ = print(\"effect\")\n  \"input\"",
    )
    .reject(&["E201"], 1);
    console(&NAMED.replace("!Print", "")).reject(&["E201"], 3);
}

#[test]
fn only_supported_values_can_be_formatted_and_names_keep_string_types() {
    for input in ["True", "[1,2]", "#(\"hidden\",8)", "1.5"] {
        let src = format!("main!Print = {input} |> f\"value $0\" print");
        console(&src).reject(&["T001"], 1);
    }
    console(&NAMED.replace("\"otra\"", "8")).reject(&["T001"], 3);
    for seed in ["\"text\"", "7"] {
        let src = format!("main = {seed} |> f\"value $0.0\"");
        App::new(5, &src, PURE).reject(&["T001"], 1);
    }
}

#[test]
fn decimal_is_explicit_in_both_value_and_print_templates() {
    for (header, stage) in [("main", ""), ("main!Print", " print")] {
        for expression in [
            "8 |> f\"value $0\"",
            "\"eight\" |> f\"value $0:d\"",
            "#(\"eight\",8) |> f\"value $0.1\"",
            "#(\"eight\",8) |> f\"value $0.0:d\"",
        ] {
            let source = format!("{header} = {expression}{stage}");
            console(&source).reject(&["T001"], 1);
        }
        for unknown in [":x", ":D", ":s", ":unsupported"] {
            let source = format!("{header} = \"x\" |> f\"value $0{unknown}\"{stage}");
            console(&source).reject(&["P004"], 1);
        }
    }
}

#[test]
fn decimal_signs_punctuation_and_escaped_colons_are_distinct() {
    let source = r#"main!Print = "A",-8,0 |> f"$0: $1:d, $2:d. $0:3 $0\u{3a}d $$1:d $0:" print"#;
    assert_eq!(console(source).run(""), "A: -8, 0. A:3 A:d $1:d A:\n");
    let pure = r#"main!Print =
  let s = "A",-8,0 |> f"$0: $1:d, $2:d. $0:3 $0\u{3a}d $$1:d $0:"
  print(s)"#;
    assert_eq!(console(pure).run(""), "A: -8, 0. A:3 A:d $1:d A:\n");
}

#[test]
fn a_print_binding_holds_the_text_and_the_value_keeps_its_own_name() {
    let stock = r#"main!Print =
  let stock = -8
  let shown = stock |> f"Stock $0:d" print
  let next = stock + 1
  next |> f"Stock $0:d" print"#;
    assert_eq!(console(stock).run(""), "Stock -8\nStock -7\n");
    console(&stock.replace("stock + 1", "shown + 1")).reject(&["T001"], 4);
    let tuple = r#"main!Print =
  let item = #("gate",8)
  let shown = item |> f"$0.0 $0.1:d" print
  item |> f"$0.1:d $0.0" print"#;
    assert_eq!(console(tuple).run(""), "gate 8\n8 gate\n");
}

#[test]
fn escaped_dollars_and_projected_values_are_data_not_expressions() {
    let source = r#"main!Print = 8 |> f"Price $$$0:d, slot \u{24}0:d" print"#;
    assert_eq!(console(source).run(""), "Price $8, slot $0:d\n");
    let source = r#"main!Print = #(f"$$1:d $$label",8) |> f"$0.0 $0.1:d" print
label = "hidden""#;
    assert_eq!(console(source).run(""), "$1:d $label 8\n");
    for selector in ["$0.name", "$0..1", "$0.-1", "$0.+1", "$0foo"] {
        let src = format!("main!Print = \"A\" |> f\"é {selector}\" print");
        let issue = console(&src).reject(&["P004"], 1);
        assert_eq!(
            issue["column"],
            src.chars().position(|c| c == '$').unwrap() + 1,
            "{issue}"
        );
    }
}

#[test]
fn tuple_selectors_have_a_bounded_depth() {
    let nested = |n: usize| {
        let value = (0..n).fold("8".to_string(), |v, _| format!("#({v},\"other\")"));
        format!(
            "main!Print = {value} |> f\"value $0{}:d\" print",
            ".0".repeat(n)
        )
    };
    assert_eq!(console(&nested(16)).run(""), "value 8\n");
    console(&nested(17)).reject(&["P004"], 1);
}

#[test]
fn missing_noncanonical_and_overflowing_indices_cannot_select_another_input() {
    for selector in [
        "$1",
        "$-1",
        "$00",
        "$4294967296",
        "$18446744073709551615",
        "$18446744073709551616",
        "$0.00",
        "$0.2",
        "$0.4294967296",
        "$0.18446744073709551615",
        "$0.18446744073709551616",
    ] {
        let value = if selector.starts_with("$0.") {
            "#(\"one\",2)"
        } else {
            "\"one\""
        };
        let src = format!("main = {value} |> f\"value {selector}\"");
        let project = App::new(5, &src, PURE);
        let codes: &[&str] = match selector {
            "$0.2" => &["T001"],
            // A 32-bit target can reject these values before tuple checking.
            "$0.4294967296" | "$0.18446744073709551615" if usize::BITS < 64 => &["P004"],
            "$0.4294967296" | "$0.18446744073709551615" => &["T001"],
            _ => &["P004"],
        };
        let issue = project.reject(codes, 1);
        assert!(
            issue["column"].as_u64().unwrap() <= src.chars().count() as u64,
            "{issue}"
        );
    }
    App::new(5, "main = 1,2 |> f\"only $0:d\"", PURE).reject(&["P007"], 1);
    let bad = console("main!Print = 1 |> f\"é $18446744073709551616\" print");
    assert!(!bad.command(&["build"], "").status.success());
    assert!(!bad.0.path().join("build/main.escript").exists());
}

#[test]
fn remainder_concatenation_and_ordinary_print_keep_their_meanings() {
    let src = r#"main!Print =
  let n = 17 % 5
  let s = "A" <> "iv"
  n == 2 -> print(f"ok $s $$")
  _ -> print("wrong")"#;
    let four = src
        .replace("print(f\"ok $s $$\")", "~p\"ok $s $$\"")
        .replace("print(\"wrong\")", "~p\"wrong\"");
    for (edition, source) in [(4, four.as_str()), (5, src)] {
        assert_eq!(App::new(edition, source, PRINT).run(""), "ok Aiv $\n");
    }
    assert_eq!(
        console("main!Print =\n  let s = \"Aiv\" |> print\n  print(s <> \"!\")").run(""),
        "Aiv\nAiv!\n"
    );
}
