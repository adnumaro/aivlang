//! Exercise edition 3 through the installed compiler interface, including BEAM.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const PRINT: &str = "imports=['aiv/console']\ngrants=['Print']";

fn project(edition: u8, source: &str, policy: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition={edition}\nentry='main'\n[modules.main]\nexports=['main']\n{policy}\n"),
    )
    .unwrap();
    dir
}

fn check(dir: &TempDir, ok: bool) -> Value {
    let out = Command::new(KIT)
        .args([if ok { "inspect" } else { "check" }, "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn reject(source: &str, policy: &str, code: &str) -> Value {
    let err = check(&project(3, source, policy), false);
    assert_eq!(err["code"], code, "{source:?} {err}");
    err
}

#[test]
fn equations_infer_local_calls_and_run_on_beam() {
    let source = r#"main!Print = console.println(greeting("Aiv"))
greeting name = join("Hello, ", name) <> "!"
join prefix:String name = prefix <> name"#;
    let dir = project(3, source, PRINT);
    let ok = check(&dir, true);
    assert_eq!(ok["effects"]["main.main"], json!(["Print"]));
    assert_eq!(ok["effects"]["main.greeting"], json!([]));
    let out = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"Hello, Aiv!\n");
    for edition in [1, 2] {
        assert_eq!(
            check(&project(edition, source, PRINT), false)["code"],
            "P001"
        );
    }
}

#[test]
fn existing_modules_and_expression_syntax_still_work() {
    for source in [
        "// existing\nimport aiv/console\npub command main() ! {Print} { console.println(\"ok\") }",
        "fn add(x,y) { x+y }\npub pure main() { add(1,2) }",
        "pure add(x,y) { x+y }\npub pure main() { add(1,2) }",
        "\r\n  main = mul(3, 5)   \r\n  mul a:Int b:Int = (a + 3) * b\r\n",
        r#"main = "@external // /// /* */ = } fn trap() {""#,
        "main = !False",
        "main = classify(2)\nclassify n = case n >= 1 && n <= 6 {\n  True -> 1\n  False -> 0\n}",
        "main =\r\n  add(\r\n    2, 4,\r\n  )\r\n\r\nadd x y = x + y",
        "main = {\n  let x = 1\n  (x + 2) * 3\n}",
        "main = case 3 { n if (n > 1 && n < 4) -> True _ -> False }",
        "main = { let x = 1 x + 2 }",
        "main = size([#(1, 2)], 3)\nsize xs:List(#(Int, Int)) bias:Int = case xs { [] -> bias _ -> 1 }",
    ] {
        check(&project(3, source, PRINT), true);
    }
    check(
        &project(3, "main value:json.Value = value", "imports=['aiv/json']"),
        true,
    );
}

#[test]
fn qualified_continuations_resolve_independently_of_other_calls() {
    for source in [
        "main!Print = console\n  .println(\"ok\")",
        "main!Print = console.\r\n  println(\"ok\")",
    ] {
        let ok = check(&project(3, source, PRINT), true);
        assert_eq!(ok["effects"]["main.main"], json!(["Print"]));
        reject(source, "grants=['Print']", "T001");
        let err = reject(source, "imports=['one/console','two/console']", "P003");
        assert_eq!(err["line"], 1);
        assert_eq!(err["column"], 14);
    }
}

#[test]
fn uses_only_authorized_unambiguous_names_and_exports() {
    let policy =
        "imports=['lib/math']\ncalls=['lib/math.add']\n[modules.'lib/math']\nexports=['add','sub']";
    let dir = project(3, "main = math.add(3, 4)", policy);
    fs::create_dir(dir.path().join("src/lib")).unwrap();
    fs::write(
        dir.path().join("src/lib/math.aivl"),
        "add a b = a + b\nsub a b = a - b\nsecret = 0",
    )
    .unwrap();
    check(&dir, true);
    fs::write(dir.path().join("src/main.aivl"), "main = math.sub(3, 4)").unwrap();
    assert_eq!(check(&dir, false)["code"], "A010");
    fs::write(dir.path().join("src/main.aivl"), "main = math.secret()").unwrap();
    assert_eq!(check(&dir, false)["code"], "T001");
    let err = reject(
        "main = math.add(3, 4)",
        "imports=['one/math','two/math']",
        "P003",
    );
    assert_eq!(err["column"], 8);
    assert!(err["message"].as_str().unwrap().contains("Ambiguous"));
    reject(
        "main!Print = console.println(\"x\")",
        "grants=['Print']",
        "T001",
    );
    reject(
        "main!Print = console.println(\"x\")",
        "imports=['aiv/console']",
        "E301",
    );
    reject("other = 1", "", "A006");
}

#[test]
fn effects_keep_scopes_and_use_original_source_offsets() {
    let ok = check(
        &project(
            3,
            "main!Read<cards> = cards.get(cards.key(\"id\"))",
            "grants=['Read<cards>']",
        ),
        true,
    );
    assert_eq!(ok["effects"]["main.main"], json!(["Read<cards>"]));
    check(
        &project(
            3,
            "main!Print,Clock = announce(clock.now())\nannounce _value:Int!Print = console.println(\"seen\")",
            "imports=['aiv/clock','aiv/console']\ngrants=['Print','Clock']",
        ),
        true,
    );
    let err = reject(
        "main = changed()\r\nchanged = #(\"ñλ\", console.println(\"no\"))",
        PRINT,
        "E201",
    );
    assert_eq!(err["line"], 2);
    assert_eq!(err["column"], 19);
    let err = reject("main = wrong()\nwrong = #(\"ñλ\", 1 + True)", "", "T001");
    assert_eq!(err["line"], 2);
    assert_eq!(err["column"], 21);
}

#[test]
fn equations_reject_hidden_definitions_multiple_statements_and_comments() {
    for source in [
        "main =",
        "main split",
        "main = 1 2",
        "main = let x = 1",
        "main = 1\nmain = 2",
        "main = 1 } fn injected() { 2",
        "main = 1 } import extra fn injected() { 2",
        "main = 1 } pub fn main() { 2",
        "main = 1 } const x = 1 fn hidden() { 2",
        "main = 1 } @external(erlang, \"erlang\", \"abs\") fn h() { 0",
        "main = {\n1\n}",
        "main =\n1",
        "main = 1\n  2",
        "main = 1\n  extra = 2",
        "main = 1\n  } fn hidden() { 2",
        "main = \"abc\ndef\"",
        "main = 1\nfn other() { 2 }",
        "main a,b = a",
        "main a: = a",
        "main!Print, = 1",
        "main!Print,Print = 1",
        "main = 1 // comment",
        "// header\nmain = 1",
        "main = 1\n/// after",
        "//// header\nmain = 1",
    ] {
        reject(source, PRINT, "P003");
    }
    assert_eq!(reject("main = \"λ\" // note", "", "P003")["column"], 12);
    reject("main!Broken = 1", "", "P002");
}
