//! Local compilation only. The Kit needs neither Node nor OTP to emit modules.
mod projects;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const CLIENT: &str = "entry='app'
[modules.app]
exports=['main']
imports=['shared/domain']
calls=[]
[modules.'shared/domain']
exports=[]
";

fn client() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/shared")).unwrap();
    projects::modules(&root, &CLIENT);
    fs::write(root.join("src/shared/domain.aivl"), "Model(title String)\n").unwrap();
    fs::write(root.join("src/app.aivl"), "main = Model(\"Ready\")\n").unwrap();
    dir
}

fn build(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.args(["build", "--target", "javascript"])
        .arg(dir)
        .env("PATH", "");
    cmd
}

#[cfg(feature = "javascript")]
#[track_caller]
fn success(dir: &Path) {
    let out = build(dir).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[track_caller]
fn refused(out: Output, why: &str) {
    assert!(!out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(why),
        "{out:?}"
    );
}

#[test]
fn plan_a_pure_client_without_installing_a_backend_or_emitting_files() {
    let dir = client();
    let root = dir.path();
    let prepare = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aivk"))
            .arg("prepare")
            .arg(root)
            .args(args)
            .env("PATH", "")
            .output()
            .unwrap()
    };
    let report = |out: Output| {
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(report(prepare(&["--plan"]))["kit"], "console");
    let plan = || prepare(&["--target", "javascript", "--plan"]);
    assert_eq!(
        report(plan()),
        serde_json::json!({"ok":true,"kit":"javascript","plan":true,"required":[],"installed":[]})
    );
    let out = prepare(&["--target", "javascript"]);
    if cfg!(feature = "javascript") {
        assert_eq!(
            report(out),
            serde_json::json!({"ok":true,"plan":false,"required":[],"installed":[]})
        );
    } else {
        refused(out, "X107");
    }
    for spec in [
        CLIENT.replace("imports=", "grants=['Machine']\nimports="),
        // A program with a key is a service.
        format!("{CLIENT}[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_KEY'\n[postgres]\nrole='aiv_tour'\n"),
    ] {
        projects::modules(&root, &spec);
        refused(plan(), "J001");
    }
    projects::modules(&root, &CLIENT);
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(root.join("infra/http.toml"), "").unwrap();
    refused(plan(), "J001");
    assert!(!root.join("build").exists());
}

#[cfg(not(feature = "javascript"))]
#[test]
fn default_kit_omits_javascript_and_rejects_it_before_emitting_anything() {
    let dir = client();
    let help = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["build", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(!String::from_utf8_lossy(&help.stdout).contains("javascript"));
    let output = build(dir.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    refused(output, "--target");
    assert!(!dir.path().join("build").exists());
}

#[cfg(feature = "javascript")]
#[test]
fn pure_modules_load_the_local_prelude_and_stale_modules_are_removed() {
    let dir = client();
    let root = dir.path();
    let js = root.join("build/js");
    success(root);
    let entry = fs::read_to_string(js.join("app.mjs")).unwrap();
    assert!(
        entry.contains("export function main()") && entry.contains("./shared/domain.mjs"),
        "{entry}"
    );
    let domain = fs::read_to_string(js.join("shared/domain.mjs")).unwrap();
    assert!(
        domain.contains("../aiv-runtime.mjs") && domain.contains("export class Model"),
        "{domain}"
    );
    assert_eq!(
        fs::read_to_string(js.join("aiv-runtime.mjs")).unwrap(),
        aiv_core::javascript::PRELUDE
    );
    assert!(!js.join("gleam.mjs").exists());
    let notice = fs::read_to_string(js.join("LICENCE")).unwrap();
    assert!(notice.contains("Gleam 1.19.2") && notice.contains("Aiv packaging changes"));
    assert!(notice.ends_with(include_str!("../../../compiler/LICENCE")));
    success(root);
    assert_eq!(fs::read_to_string(js.join("app.mjs")).unwrap(), entry);
    fs::remove_file(root.join("src/shared/domain.aivl")).unwrap();
    projects::modules(&root, &CLIENT.split_once("imports").unwrap().0);
    fs::write(root.join("src/app.aivl"), "main = 7\n").unwrap();
    success(root);
    assert!(!js.join("shared").exists());
}

#[cfg(feature = "javascript")]
#[test]
fn link_multiline_runtime_imports_without_changing_user_paths_or_strings() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/nested/helpers")).unwrap();
    projects::modules(&root, &"entry='app'
[modules.app]
exports=['main']
imports=['nested/helpers/aiv_runtime']
calls=['any']
[modules.'nested/helpers/aiv_runtime']
exports=['literal']
");
    fs::write(
        root.join("src/app.aivl"),
        r#"main = ["./gleam.mjs", ..aiv_runtime.literal]
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/nested/helpers/aiv_runtime.aivl"),
        r#"literal = copy(["../../gleam.mjs","import { x } from \"../../gleam.mjs\";"])

copy xs = case xs
  [] -> []
  [x, ..rest] -> [x, ..copy(rest)]
"#,
    )
    .unwrap();
    success(root);
    let js = root.join("build/js");
    let entry = fs::read_to_string(js.join("app.mjs")).unwrap();
    assert!(
        entry.contains(r#"from "./nested/helpers/aiv_runtime.mjs";"#),
        "{entry}"
    );
    assert!(entry.contains(r#"from "./aiv-runtime.mjs";"#), "{entry}");
    assert!(entry.contains(r#""./gleam.mjs""#), "{entry}");
    let nested = fs::read_to_string(js.join("nested/helpers/aiv_runtime.mjs")).unwrap();
    assert!(nested.contains("import {\n"), "{nested}");
    assert!(
        nested.contains(r#"} from "../../aiv-runtime.mjs";"#),
        "{nested}"
    );
    assert!(nested.contains(r#""../../gleam.mjs""#), "{nested}");
    assert!(
        nested.contains(r#"import { x } from \"../../gleam.mjs\";"#),
        "{nested}"
    );
}

#[cfg(feature = "javascript")]
#[test]
fn unapproved_targets_and_services_never_emit_a_client() {
    let dir = client();
    let root = dir.path();
    refused(
        build(root).arg("--freestanding").output().unwrap(),
        "--freestanding",
    );
    for spec in [
        CLIENT.replace("imports=", "grants=['Machine']\nimports="),
        CLIENT.replace("['shared/domain']", "['shared/domain','aiv/console']"),
        CLIENT.replace("['shared/domain']", "['shared/domain','aiv/html']"),
        // A program with a key is a service.
        format!("{CLIENT}[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_KEY'\n[postgres]\nrole='aiv_tour'\n"),
    ] {
        projects::modules(&root, &spec);
        refused(build(root).output().unwrap(), "J001");
    }
    projects::modules(&root, &CLIENT);
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(root.join("infra/http.toml"), "").unwrap();
    refused(build(root).output().unwrap(), "J001");
    assert!(!root.join("build/js").exists());
}

#[cfg(feature = "javascript")]
#[test]
fn types_spelling_and_effects_are_checked_before_publishing() {
    let dir = client();
    let root = dir.path();
    for (body, code) in [
        ("main = Model(True)", "T001"),
        ("main = f\"{x}\"", "P007"),
        ("main!Print = 1", "J001"),
        ("main = 9007199254740993", "J002"),
    ] {
        fs::write(root.join("src/app.aivl"), body).unwrap();
        refused(build(root).output().unwrap(), code);
    }
    assert!(!root.join("build/js").exists());
}

#[cfg(feature = "javascript")]
#[test]
fn a_build_leaves_the_corrections_only_if_the_client_can_run() {
    let dir = client();
    let root = dir.path();
    let app = root.join("src/app.aivl");
    // This refusal comes after the check, with the place in the file as it is.
    let wrong = "main =\n  let n = 9007199254740993\n  n\n";
    fs::write(&app, wrong).unwrap();
    let out = build(root).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    refused(out, "J002");
    assert!(said.contains("src/app.aivl:2:11\n"), "{said}");
    assert!(said.contains("|   let n = 9007199254740993"), "{said}");
    assert_eq!(fs::read_to_string(&app).unwrap(), wrong);
    fs::write(&app, wrong.replace("9007199254740993", "7")).unwrap();
    success(root);
    assert_eq!(fs::read_to_string(&app).unwrap(), "main =\n  n = 7\n  n\n");
}

#[test]
#[cfg(all(unix, feature = "javascript"))]
fn never_follow_output_symlinks() {
    let dir = client();
    let target = tempdir().unwrap();
    let root = dir.path();
    std::os::unix::fs::symlink(target.path(), root.join("build")).unwrap();
    refused(build(root).output().unwrap(), "B003");
    assert!(!target.path().join("js").exists());
}

#[cfg(feature = "javascript")]
#[test]
fn preserve_previous_and_unmanaged_outputs() {
    let dir = client();
    let root = dir.path();
    let js = root.join("build/js");
    success(root);
    let entry = js.join("app.mjs");
    let previous = fs::read(&entry).unwrap();
    fs::write(root.join("src/app.aivl"), "main = Model(True)").unwrap();
    refused(build(root).output().unwrap(), "T001");
    assert_eq!(fs::read(&entry).unwrap(), previous);
    fs::write(root.join("src/app.aivl"), "main = 8").unwrap();
    let extra = js.join("shared/other.mjs");
    fs::write(&extra, "unmanaged").unwrap();
    refused(build(root).output().unwrap(), "B003");
    assert_eq!(fs::read_to_string(&extra).unwrap(), "unmanaged");
    fs::remove_file(extra).unwrap();
    fs::write(&entry, "edited").unwrap();
    refused(build(root).output().unwrap(), "B003");
    assert_eq!(fs::read_to_string(&entry).unwrap(), "edited");
}

/// The decimal slot of a template named a module that no target but the BEAM has.
/// The client checked and built, then failed when it ran.
#[cfg(feature = "javascript")]
#[test]
fn a_decimal_slot_of_a_template_needs_no_module() {
    let dir = client();
    let root = dir.path();
    let source = "main = \"n\",3 |> f\"$0 ($1:d)\"\n";
    fs::write(root.join("src/app.aivl"), source).unwrap();
    success(root);
    let code = fs::read_to_string(root.join("build/js/app.mjs")).unwrap();
    assert!(code.contains("BigInt(n).toString()"), "{code}");
    assert!(!code.contains("$template"), "{code}");
}

/// The file names exist only in the output, because the sources end in `.aivl`.
#[cfg(feature = "javascript")]
#[test]
fn a_private_term_that_only_the_output_holds_is_refused() {
    let dir = client();
    let list = tempdir().unwrap();
    let list = list.path().join("list.txt");
    for term in ["app.mjs", "shared/domain.mjs"] {
        fs::write(&list, term).unwrap();
        refused(build(dir.path()).env("AIV_PRIVATE_TERMS", &list).output().unwrap(), "P428");
        assert_eq!(fs::read_dir(dir.path().join("build")).unwrap().count(), 0);
    }
}

/// The first use computes the value, and every later one returns the same object. Node runs
/// the client here, as for the site.
#[cfg(feature = "javascript")]
#[test]
fn a_client_computes_a_value_once() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/shared")).unwrap();
    projects::modules(&root, &"entry='app'\n[modules.app]\nexports=['main','value','delete','pair','nothing','deep','title','of','tide']\nimports=['shared/seats']\ncalls=['any']\n[modules.'shared/seats']\nexports=['each']\n");
    fs::write(
        root.join("src/shared/seats.aivl"),
        "each = count(1000, [])\ncount n acc = case n\n  0 -> acc\n  _ -> count(n - 1, [n, ..acc])\n",
    )
    .unwrap();
    // `value` and `delete` are names that the generated code or JavaScript could take.
    fs::write(
        root.join("src/app.aivl"),
        "main = #(value, seats.each)\nvalue = title <> \"!\"\ndelete = #(value, 1)\npair = #(\"A\", 1)\nnothing = none(3)\nnone n = case n\n  0 -> Nil\n  _ -> none(n - 1)\ndeep = down(1000000)\ndown n = case n\n  0 -> 0\n  _ -> 1 + down(n - 1)\ntitle = \"Board\"\nof n = #(title, n)\ntide = pick(9)\npick n =\n  n > 5 -> moon\n  _ -> \"x\"\nmoon = tide <> \"!\"\n",
    )
    .unwrap();
    success(root);
    fs::write(
        root.join("try.mjs"),
        r#"import assert from "node:assert/strict";
import * as app from "./build/js/app.mjs";
import * as seats from "./build/js/shared/seats.mjs";
const once = name => assert.equal(app[name](), app[name]());
assert.equal(app.value(), "Board!");
assert.deepEqual(app.pair(), ["A", 1]);
const [remove] = Object.keys(app).filter(name => name.startsWith("delete"));
assert.deepEqual(app[remove](), ["Board!", 1]);
["main", "pair", remove].forEach(once);
assert.equal(app.main()[1], seats.each());
assert.equal(app.nothing(), undefined);
// A function with a parameter builds its result in each call.
assert.notEqual(app.of(1), app.of(1));
// A value that fails is not kept.
for (const _ of [1, 2]) assert.throws(() => app.deep(), RangeError);
// The stack was full, and no value counts as being computed after that.
assert.equal(app.value(), "Board!");
const message = "app.tide needs app.moon, and app.moon needs app.tide, so neither can be computed. Remove one of these uses.";
for (const _ of [1, 2]) assert.throws(() => app.tide(), { message });
console.log("ok");
"#,
    )
    .unwrap();
    let run = Command::new("node").arg("try.mjs").current_dir(root).output();
    let run = run.unwrap();
    assert!(run.status.success(), "{run:?}");
    let code = fs::read_to_string(root.join("build/js/app.mjs")).unwrap();
    assert_eq!(code.matches("$once = ").count(), 8, "{code}");
}

/// tests/lists.rs runs the same source on OTP, and bench/arm64/check.sh on Linux ARM64. The
/// last answer comes from a list of 200,000 elements, which a recursion does not survive here.
#[cfg(feature = "javascript")]
#[test]
fn a_client_goes_through_a_list_without_a_function_value_or_a_stack() {
    let source = format!("main = answers\n{}", include_str!("fixtures/lists.aivl"));
    let wanted = include_str!("fixtures/lists.txt").trim_end();
    let script = r#"import { readFileSync } from "node:fs";
assert.equal(app.main(), "WANTED");
// A value that is computed once and a number in a template have a function of their own.
const own = /\$once\("app", "\w+", \(\) =>|\(\(n\) => BigInt/g;
const code = readFileSync("build/js/app.mjs", "utf8").replace(own, "");
assert(!code.includes("=>") && !code.includes("$list.") && !/function *\(/.test(code), code);
"#;
    node("main", &source, &script.replace("WANTED", wanted));
}

/// Whoever gets the client gets what the forms grant, so an environment that trusts keys
/// asks for their approval here too.
#[cfg(feature = "javascript")]
#[test]
fn a_client_that_nobody_approved_is_not_built() {
    let dir = client();
    let keys = tempdir().unwrap();
    let (key, trust) = (keys.path().join("alice"), keys.path().join("trust"));
    let kit = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
        command.args(args).arg("--key").arg(&key).current_dir(dir.path());
        let out = command.env("AIV_TRUST_FILE", &trust).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        said.trim_end().rsplit(' ').next().unwrap().to_owned()
    };
    let public = kit(&["contract", "key", "alice"]);
    fs::write(&trust, format!("project shop\napprover alice {public}\n")).unwrap();
    let trusted = || build(dir.path()).env("AIV_TRUST_FILE", &trust).output().unwrap();
    refused(trusted(), "Nobody has approved the forms of this project.");
    assert!(!dir.path().join("build/js").exists());
    let expect = kit(&["contract", "seal"]);
    kit(&["contract", "seal", "--expect", &expect]);
    // The approval is checked by OTP, so this build needs a path.
    let path = std::env::var_os("PATH").unwrap();
    let out = build(dir.path()).env("AIV_TRUST_FILE", &trust).env("PATH", path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// Builds a client of one module and runs assertions against it in Node.
#[cfg(feature = "javascript")]
fn node(exports: &str, source: &str, script: &str) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let names: Vec<_> = exports.split(' ').map(|name| format!("'{name}'")).collect();
    let names = names.join(",");
    projects::modules(
        &root,
        &format!("entry='app'\n[modules.app]\nexports=[{names}]\n"),
    );
    fs::write(root.join("src/app.aivl"), source).unwrap();
    success(root);
    let head = "import assert from \"node:assert/strict\";\nimport * as app from \"./build/js/app.mjs\";\n";
    fs::write(root.join("try.mjs"), format!("{head}{script}")).unwrap();
    let run = Command::new("node").arg("try.mjs").current_dir(root).output();
    let run = run.unwrap();
    assert!(run.status.success(), "{run:?}");
}

/// Alternatives and fields with the names of JavaScript's own objects, text that looks like
/// a template, and the signs of a division.
#[cfg(feature = "javascript")]
#[test]
fn names_strings_and_divisions_of_a_source_keep_their_meaning_in_javascript() {
    node(
        "main sum odd half rest text",
        r#"Object = Array(constructor Int, prototype Int, then Int, name Int, length Int) | Math(Int) | Symbol
main = Nil
sum n Int = weigh(Array(constructor: n, prototype: 2, then: 3, name: 4, length: 5)) + weigh(Math(7)) + weigh(Symbol)
weigh o = case o
  Array(constructor, prototype, then, name, length) -> constructor + prototype + then + name + length
  Math(n) -> n / 2
  Symbol -> 0
half n Int = n / 2
rest n m = n % m
odd arguments Int = arguments
text = "a\"b\\n ${x} ` \\u{41}\u{41}\u{2028}'"
"#,
        r#"assert.equal(app.sum(1), 18);
assert.deepEqual([app.half(-7), app.rest(-7, 2), app.rest(7, -2), app.rest(7, 0)], [-3, -1, 1, 0]);
assert.equal(app.odd(3), 3);
assert.equal(app.text(), "a\"b\\n ${x} ` \\u{41}A\u2028'");
"#,
    );
}

/// Erlang fails and ARM64 stops where a Float gets too large.
#[cfg(feature = "javascript")]
#[test]
fn a_float_that_gets_too_large_stops_the_program_as_on_the_other_targets() {
    node(
        "main times plus minus over",
        "main = Nil\ntimes a b = a *. b\nplus a b = a +. b\nminus a b = a -. b\nover a b = a /. b\n",
        "const large = 1.7976931348623157e308, message = \"A Float got too large.\";
assert.throws(() => app.times(large, 2), { message });
assert.throws(() => app.plus(large, large), { message });
assert.throws(() => app.minus(-large, large), { message });
assert.throws(() => app.over(large, 0.5), { message });
assert.equal(app.times(large, 1), large);
",
    );
}

/// A function that ends in a call of another one needs no stack on Erlang.
#[cfg(feature = "javascript")]
#[test]
#[ignore = "the guide on browser clients states this limit"]
fn two_functions_that_call_each_other_last_can_go_on() {
    node(
        "main even odd",
        "main = Nil\neven n =\n  n == 0 -> True\n  _ -> odd(n - 1)\nodd n =\n  n == 0 -> False\n  _ -> even(n - 1)\n",
        "assert.equal(app.even(100000), true);\n",
    );
}
