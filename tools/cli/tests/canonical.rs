//! Edition 4 uses one surface spelling across complete projects and scoped edits.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const DOMAIN: &str = "pub type Problem { Error(field: String, reason: String) }\n";
const POLICY: &str = "entry='main'
[modules.main]
exports=['main']
imports=['domain','aiv/console','aiv/json','aiv/observe']
grants=['Print','Trace']
[modules.domain]
";

fn project(edition: u8, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/domain.aivl"), DOMAIN).unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    fs::write(
        root.join("aiv.toml"),
        format!("edition={edition}\n{POLICY}"),
    )
    .unwrap();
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
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[track_caller]
fn success(out: Output) -> Vec<u8> {
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    out.stdout
}

#[track_caller]
fn reject(out: Output, code: &str) -> Value {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(d["code"], code, "{d}");
    d
}

#[test]
fn an_import_line_is_reported_where_it_is() {
    let equations = "main!Print = ~p\"ok\"\n";
    let dir = project(4, &format!("import aiv/console\n{equations}"));
    let error = reject(kit(dir.path(), &["check", "--json"], ""), "P007");
    assert_eq!((&error["line"], &error["column"]), (&json!(1), &json!(1)));
    assert!(error["message"].as_str().unwrap().contains("import lines"));
    // A type module still names its imports, whatever its layout.
    let dir = project(4, equations);
    let types = "import aiv/json\npub type Row {\nRow(\nvalue: json.Value)\n}\n";
    fs::write(dir.path().join("src/domain.aivl"), types).unwrap();
    let policy = POLICY.replace(
        "[modules.domain]\n",
        "[modules.domain]\nimports=['aiv/json']\n",
    );
    fs::write(dir.path().join("aiv.toml"), format!("edition=4\n{policy}")).unwrap();
    success(kit(dir.path(), &["check", "--json"], ""));
}

#[test]
fn only_legacy_projects_accept_alternative_spellings() {
    for source in [
        "pub pure main() {42}",
        "import aiv/console\npub command main() ! {Print} { console.println(\"ok\") }",
        "main = { let n = 2 n + 1 }",
        "main =\n  True",
        "main = case 1 { 1 -> True _ -> False }",
        "main = case 1\n    1 -> True\n    _ -> False",
        "main = case 1\n  1 -> True\n  _ -> false",
        "main = case True\n  true -> 1\n  false -> 2",
        "main r = #{visible:r@visible(false)}",
        "main r = json.get(r,\"field\")",
        "main r = json.get((r),\"field\")",
        "main r = json.get(r,(\"field\"))",
        "main r = json.get(r,\"field\",)",
        "main = #{\"ok\":1}",
        "main = 1 |> add(2)\nadd x y = x + y",
        "main!Trace,Print = ~p(~t(\"ok\"))",
        "main!Print = console.println(\"ok\")",
        "main!Print = console\n  .println(\"ok\")",
        "main!Print = ~p(\"ok\")",
        "main!Print = ~p((\"ok\"))",
        "main!Print = ~p(\"ok\",)",
        "main!Print = greet(\"Ada\")\ngreet name!Print = ~p(f\"Hello $name\")",
        "main = Error(\"missing\")",
        "main = ~e(\"missing\")",
        "main = ~e(f\"missing\")",
        "main = ~e((\"missing\"))",
        "main = ~e(\"missing\",)",
        "main = domain.Error(field: \"name\", reason: \"empty\")",
        "main = case ~e(domain.Error(\"a\",\"b\"))\n  Error(domain.Error(reason:b,field:a)) -> a\n  Ok(name) -> name",
    ] {
        let legacy = project(3, source);
        let checked = kit(legacy.path(), &["check", "--json"], "");
        assert!(
            checked.status.success(),
            "{source:?} was already invalid: {checked:?}"
        );
        let current = project(4, source);
        let out = kit(current.path(), &["check", "--json"], "");
        assert!(!out.status.success(), "{source:?} unexpectedly compiled");
        let d = reject(out, "P007");
        assert_eq!(d["file"], "src/main.aivl", "{source:?} {d}");
        assert!(d["line"].is_number() && d["column"].is_number(), "{d}");
    }
}

#[test]
fn declarations_take_bare_parameters_and_one_equals_sign() {
    let program = |definition: &str| project(4, &format!("main = allowed(1,2)\n{definition}"));
    let good = program("allowed chapter policy = chapter >= policy");
    success(kit(good.path(), &["check", "--json"], ""));
    for definition in [
        "allowed(chapter,policy) { chapter >= policy }",
        "allowed(chapter,policy) => chapter >= policy",
        "allowed(chapter,policy) = chapter >= policy",
    ] {
        let out = kit(program(definition).path(), &["check", "--json"], "");
        assert!(
            !out.status.success(),
            "{definition:?} unexpectedly compiled"
        );
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert!(d["code"].as_str().unwrap().starts_with('P'), "{d}");
        assert_eq!(d["file"], "src/main.aivl", "{d}");
        assert_eq!(d["line"], 2, "{d}");
    }
}

#[test]
fn rejected_build_reports_original_coordinates_without_emitting_code() {
    let dir = project(4, "main = helper()\r\nhelper = #(\"λ\", false)\r\n");
    let root = dir.path();
    let issue = reject(kit(root, &["check", "--json"], ""), "P007");
    assert_eq!(
        (issue["line"].as_u64(), issue["column"].as_u64()),
        (Some(2), Some(17))
    );
    let rejected = kit(root, &["build"], "");
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("P007"));
    assert!(!root.join("build/main.escript").exists());
}

#[test]
fn type_modules_cannot_smuggle_in_a_second_function_grammar() {
    for edition in [3, 4] {
        let dir = project(edition, "main = 1");
        fs::write(
            dir.path().join("src/domain.aivl"),
            format!("{DOMAIN}pure helper() {{ 1 }}"),
        )
        .unwrap();
        let out = kit(dir.path(), &["check", "--json"], "");
        if edition == 3 {
            success(out);
        } else {
            let d = reject(out, "P007");
            assert_eq!(d["file"], "src/domain.aivl");
            assert_eq!(d["line"], 2);
        }
    }
}

#[test]
fn positional_domain_error_and_prelude_error_patterns_run_on_beam() {
    let source = r#"main!Print,Trace = ~p(render(~t(validate(""))))
validate name =
  name == "" -> ~e(domain.Error("user","empty"))
  _ -> Ok(name)
render result = case result
  Ok(name) -> name
  Error(domain.Error(field,reason)) -> f"$field $reason"
"#;
    let dir = project(4, source);
    let root = dir.path();
    let info: Value =
        serde_json::from_slice(&success(kit(root, &["inspect", "--json"], ""))).unwrap();
    assert_eq!(info["effects"]["main.main"], json!(["Print", "Trace"]));
    assert_eq!(info["effects"]["main.validate"], json!([]));
    success(kit(root, &["build"], ""));
    let out = Command::new("escript")
        .arg(root.join("build/main.escript"))
        .env("ERL_FLAGS", "+S 1")
        .env_remove("AIV_TRACE")
        .output()
        .unwrap();
    assert_eq!(success(out), b"user empty\n");
}

#[test]
fn keys_strings_and_json_braces_are_data() {
    let source = concat!(
        r#"main r = #{true:r@true,false:r@false,nested:#{ok:True},"#,
        r#"text:"false |> console.println { Error(x) }","#,
        r#"fixed:r@field,dynamic:json.get(r,r@field("")),"#,
        r#""x-y":json.get(r,"x-y"),"type":1}"#,
    );
    let dir = project(4, source);
    let bytes = success(kit(
        dir.path(),
        &["run"],
        "{\"true\":7,\"false\":false,\"field\":\"true\",\"x-y\":3}\n",
    ));
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value,
        json!({
            "true": 7, "false": false, "nested": {"ok": true},
            "text": "false |> console.println { Error(x) }",
            "fixed": "true", "dynamic": 7, "x-y": 3, "type": 1,
        })
    );

    // The short forms cannot preserve these values or expressions.
    for source in [
        r#"main!Print = ~p("$name")"#,
        r#"main = ~e("invalid code")"#,
        r#"main!Print = ~p("one" <> "two")"#,
        r#"main = ~e("missing" <> "_id")"#,
    ] {
        success(kit(project(4, source).path(), &["check", "--json"], ""));
    }
}

#[test]
fn reading_a_field_named_println_does_not_require_print() {
    let dir = project(
        4,
        r#"main = domain.View(domain.Sink("hello")).console.println"#,
    );
    fs::write(
        dir.path().join("src/domain.aivl"),
        "pub type Sink { Sink(println: String) }\npub type View { View(console: Sink) }\n",
    )
    .unwrap();
    let report: Value =
        serde_json::from_slice(&success(kit(dir.path(), &["inspect", "--json"], ""))).unwrap();
    assert_eq!(report["effects"]["main.main"], json!([]));
}

#[test]
fn sequential_effects_can_discard_nil_but_not_an_unhandled_result() {
    let source = "main!Print =\n  let _ = ~p\"one\"\n  ~p\"two\"";
    reject(
        kit(project(3, source).path(), &["check", "--json"], ""),
        "P003",
    );
    let dir = project(4, source);
    assert_eq!(success(kit(dir.path(), &["run"], "")), b"one\ntwo\n");
    let dir = project(4, "main =\n  let _ = ~e\"bad\"\n  0");
    reject(kit(dir.path(), &["check", "--json"], ""), "T004");
}

#[test]
fn canonical_spelling_does_not_infer_extra_authority_or_relax_types() {
    for (source, code) in [
        ("main = ~p\"forbidden\"", "E201"),
        ("main!Trace = observe.tap(\"fake\",1)", "P007"),
        ("main!Print = ~p(42)", "T001"),
        ("main = ~e(domain.Error(1,\"invalid\"))", "T001"),
        ("main = case True\n  False -> 0", "T001"),
    ] {
        reject(
            kit(project(4, source).path(), &["check", "--json"], ""),
            code,
        );
    }
    let dir = project(4, "main!Print = ~p\"ok\"");
    for (missing, code) in [("'Print',", "E301"), ("'aiv/console',", "A002")] {
        fs::write(
            dir.path().join("aiv.toml"),
            format!("edition=4\n{}", POLICY.replace(missing, "")),
        )
        .unwrap();
        reject(kit(dir.path(), &["check", "--json"], ""), code);
    }
}

#[test]
fn nominal_parameters_have_one_source_of_truth() {
    let source =
        "main = explain(domain.Error(\"user\",\"empty\"))\nexplain problem = problem.reason";
    let annotated = source.replace("explain problem", "explain problem:domain.Problem");
    for edition in [3, 4] {
        let dir = project(edition, &annotated);
        let root = dir.path();
        let check = || kit(root, &["check", "--json"], "");
        success(check());
        fs::write(
            root.join("aiv.toml"),
            format!(
                "edition={edition}\n{POLICY}[inputs]\n'main.explain'=['problem:domain.Problem']\n"
            ),
        )
        .unwrap();
        if edition == 3 {
            success(check());
        } else {
            reject(check(), "P007");
        }
        fs::write(root.join("src/main.aivl"), source).unwrap();
        success(check());
        fs::write(
            root.join("src/domain.aivl"),
            format!("{DOMAIN}pub type Fault {{ Fault(field: String, reason: String) }}\n"),
        )
        .unwrap();
        fs::write(
            root.join("src/main.aivl"),
            source.replace("domain.Error", "domain.Fault"),
        )
        .unwrap();
        reject(check(), "T001");
    }
}

#[test]
fn fill_owns_layout_when_switching_body_shapes() {
    let original = "before = 1\nmain = True\nafter = False\n";
    let dir = project(4, original);
    let root = dir.path();
    let path = root.join("src/main.aivl");
    for (reply, expected) in [
        (
            "let ok = 2 > 0\nok -> True\n_ -> False\n",
            "\n  let ok = 2 > 0\n  ok -> True\n  _ -> False",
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
            "let ok = case 2\n  0 -> False\n  _ -> True\nok",
            "\n  let ok = case 2\n    0 -> False\n    _ -> True\n  ok",
        ),
        ("True", " True"),
    ] {
        let output = success(kit(root, &["fill", "main.main", "--emit"], reply));
        assert_eq!(
            output,
            format!("before = 1\nmain ={expected}\nafter = False\n").as_bytes(),
            "{reply}"
        );
        fs::write(&path, output).unwrap();
    }
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn edits_recheck_the_project_and_never_mutate_the_baseline() {
    let source = "main = True\n";
    let dir = project(4, source);
    let root = dir.path();
    let ticket: Value =
        serde_json::from_slice(&success(kit(root, &["ticket", "main.main"], ""))).unwrap();
    reject(kit(root, &["fill", "main.main"], "false"), "P007");
    let batch = json!([{"operation":"main.main","base":ticket["base"],"body":"case 0 { 0 -> False _ -> True }"}]);
    reject(
        kit(
            root,
            &["compose", "--allow", "main.main"],
            &batch.to_string(),
        ),
        "P007",
    );
    assert_eq!(
        success(kit(root, &["fill", "main.main", "--emit"], "False")),
        b"main = False\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("src/main.aivl")).unwrap(),
        source
    );
    assert!(!root.join("build").exists());
}
