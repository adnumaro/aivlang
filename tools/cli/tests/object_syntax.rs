//! Exercise edition 3 object literals through the checked worker interface.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const JSON: &str = "['aiv/json']";

fn project(source: &str, imports: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports={imports}\n"),
    )
    .unwrap();
    dir
}

fn check(source: &str, imports: &str) -> Output {
    let dir = project(source, imports);
    Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap()
}

fn reject(source: &str, code: &str) -> Value {
    let out = check(source, JSON);
    assert!(!out.status.success(), "{source}: {out:?}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{source}: {d}");
    d
}

#[test]
fn nested_objects_preserve_values_and_spellings_on_beam() {
    let source = r##"main req:json.Value =
  let n = req@n(0)
  let name = req@name("")
  #{status:"ok", "delta-ms":delta(n), done:n > 0, label:f"hello $name",
    nested:#{status:req@raw, enabled:req@enabled(False)},
    "co\u{64}e":case n { 0 -> "zero" _ -> "other" },
    extra:json.array([#{}, #{hint:"#{not: syntax}", "":json.null()}]),
  }
delta n:Int = n * 2 + 1"##;
    let dir = project(source, JSON);
    let focus = Command::new(KIT)
        .args(["focus", "main.main"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(focus.status.success(), "{focus:?}");
    let card: Value = serde_json::from_slice(&focus.stdout).unwrap();
    assert_eq!(card["source"], source.split_once("\ndelta").unwrap().0);
    let mut child = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = br#"{"n":2,"name":"Aiv","raw":[false,null],"enabled":true}
{"n":"2","raw":null}
"#;
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let extra = json!([{}, {"hint":"#{not: syntax}", "":null}]);
    assert_eq!(
        rows,
        vec![
            json!({"status":"ok","delta-ms":5,"done":true,"label":"hello Aiv",
            "nested":{"status":[false,null],"enabled":true},"code":"other","extra":extra}),
            json!({"status":"ok","delta-ms":1,"done":false,"label":"hello ",
            "nested":{"status":null,"enabled":false},"code":"zero","extra":extra}),
        ]
    );
}

#[test]
fn multi_subject_cases_keep_field_boundaries() {
    for source in [
        r#"main = #{flag:case 1, 2 { 1, 2 -> true _, _ -> false }, next:3}"#,
        r#"main = #{flag:case {1}, "x", false { _, _, _ -> "ok" }, "next":true,}"#,
        "main = #{v:case 1,\n  case 2,3 { _, _ -> 1 } { _, _ -> #{a:0} },\n  b:2}",
    ] {
        let out = check(source, JSON);
        assert!(out.status.success(), "{source}: {out:?}");
    }
    for source in [
        "main = #{x:case 1,2 { _, _ -> 0 },x:1}",
        "main = #{x:case 1,2 { _, _ -> 0 },1}",
        "main = #{x:case 1,2 { _, _ -> 0 },,}",
    ] {
        reject(source, "P004");
    }
    reject("main = #{x:case 1, y:2}", "T001");
}

#[test]
fn objects_need_the_authorized_json_module_and_keep_tuple_syntax() {
    for imports in ["[]", "['other/json']"] {
        let out = check("main = #{}", imports);
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], "A002", "{d}");
    }
    for source in [
        "main = #(1, 2)",
        "main = json.obj([#(\"explicit\", #{})])",
        "main = report(3)\nreport n:Int =\n  n > 0 -> #{n:n, sum:n + 1}\n  _ -> #{}",
        "main =\n  let value = #{k: False}\n  #{copy:value}",
        "main = #{n:{ let x = 1 x + 2 }}",
        "main = #{n: json.get(#{x:1}, \"x\")}",
        "main = #{name:\"a\", \"Name\":\"b\", \"\\\\n\":1, \"\\n\":2}",
    ] {
        let out = check(source, JSON);
        assert!(out.status.success(), "{source}: {out:?}");
    }
}

#[test]
fn field_types_must_be_concrete_and_errors_retain_source_positions() {
    for source in [
        "main = #{x:Nil}",
        "main = #{x:1.0}",
        "main = #{x:Ok(1)}",
        "main = #{x:#(1,2)}",
        "main = #{x:[1]}",
        "main = f(1)\nf x = #{x:x}",
        "main = 0\nf x = #{x:x}",
        "Signal = Idle | End\nmain = #{x:Idle}",
    ] {
        reject(source, "T003");
    }
    reject("main = #{x: fn(a) { a }}", "E203");
    reject("main = #{x: (json.value)([1])}", "E203");
    let d = reject("main = #{v: \"λ\",\r\n  y: [1, 2]}", "T003");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 6);
    let d = reject("main = #{x: 1,\n  y: 1+True}", "T001");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 8);
}

#[test]
fn keys_are_static_and_unique_within_each_object_after_decoding() {
    for source in [
        "main = #{k:1,k:2}",
        r#"main = #{k:1, "k":2}"#,
        r#"main = #{x:1, "\u{78}":2}"#,
        r#"main = #{"é":1, "\u{e9}":2}"#,
        r#"main = #{"\n":1, "\u{a}":2}"#,
        r#"main = #{child:#{a:1,a:2}}"#,
        r#"main = #{f"$name":1}"#,
        "main = #{(k):1}",
        "main = #{1:2}",
    ] {
        reject(source, "P004");
    }
    let d = reject("main = #{k:1,\n  k:2}", "P004");
    assert_eq!(d["line"], 2);
    assert_eq!(d["column"], 3);
}

#[test]
fn malformed_fields_cannot_escape_their_group_or_hide_a_statement() {
    for bad in [
        "# {}",
        "#{",
        "#{,}",
        "#{x}",
        "#{x:}",
        "#{x:1",
        "#{x:1,,}",
        "#{x: ,y:1}",
        "#{x:1 y:2}",
        "#{x:1 2}",
        "#{x:1\n  2}",
        "#{x:1 +}",
        "#{x:let y = 1 y}",
        "#{x:1), y:(2}",
        "#{x:[1)}",
        "#{x:1)), #(\"other\",json.value((2}",
        "#{x:1, pub fn hidden() { 2 }}",
        "#{x:1 import other}",
        "#{x:1, nested:#{y:2 3}}",
        "#{x:1, nested:#{y:2}",
    ] {
        reject(&format!("main = {bad}"), "P004");
    }
    reject("main = #{x: 1} fn hidden() { 2 }", "P003");
    reject(
        "main = #{x: 1,\n  @external(erlang, \"erlang\", \"abs\") fn hidden() { 2 } }",
        "P003",
    );
}

#[test]
fn multiline_objects_cannot_bypass_single_line_bindings_or_decision_rows() {
    for object in [
        "#{\n    n:1\n  }",
        "#{\n    n:1,\n  }",
        "#{n:1,\n    m:2}",
        "#{n:\n    1}",
        "#{n\n    :1}",
        "#{n:1,\r\n  }",
        "#{nested:#{\n    x:1}}",
    ] {
        let out = check(&format!("main = {object}"), JSON);
        assert!(out.status.success(), "{object}: {out:?}");
        reject(&format!("main =\n  let x = {object}\n  x"), "P003");
        reject(
            &format!("main =\n  1 > 0 -> {object}\n  _ -> #{{}}"),
            "P003",
        );
    }
}

#[test]
fn object_nesting_is_bounded() {
    let nested = |n| format!("main = {}0{}", "#{x:".repeat(n), "}".repeat(n));
    let out = check(&nested(16), JSON);
    assert!(out.status.success(), "{out:?}");
    reject(&nested(17), "P004");
    reject(
        &format!("main = #{{x:{}0{}}}", "(".repeat(65), ")".repeat(65)),
        "P004",
    );
}
