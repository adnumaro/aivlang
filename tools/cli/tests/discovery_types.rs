//! Discovery compares checked types in the caller's scope.
mod projects;
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

fn project(app: &str, policy: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/app.aivl"), app).unwrap();
    projects::modules(&dir.path(), &format!("entry='app'\n[modules.app]\nexports=['main']\n{policy}"));
    dir
}

fn discover(dir: &TempDir, op: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir.path())
        .args(["discover", op])
        .args(flags)
        .output()
        .unwrap()
}

#[track_caller]
fn expect(dir: &TempDir, op: &str, flags: &[&str], signatures: &[&str]) {
    let out = discover(dir, op, flags);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{flags:?} {out:?}"
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), signatures, "{flags:?}");
}

#[track_caller]
fn reject(dir: &TempDir, op: &str, flags: &[&str]) {
    let out = discover(dir, op, &[flags, &["--json"]].concat());
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{flags:?} {out:?}"
    );
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["ok"], false, "{flags:?} {error}");
    assert_eq!(error["code"], "D003", "{flags:?} {error}");
}

fn records() -> TempDir {
    let dir = project(
        "main = 0
route request Request local staff.User = 0
remote_id user domain.User = user.id
local_id user staff.User = user.id
increment n = n + 1",
        "imports=['domain','staff','vault']
calls=['any']
[modules.domain]
imports=['vault']
calls=['any']
[modules.staff]
[modules.vault]
exports=['issue']",
    );
    for (module, source) in [
        (
            "domain",
            "User(id Int)
Box(a) = Box(value a)
Request(owner Box(User), token Token)",
        ),
        // The same name in another module. Then a type that only its module builds.
        ("staff", "User(id Int)"),
        ("vault", "Token(secret String)\nissue text = Token(text)"),
    ] {
        fs::write(dir.path().join(format!("src/{module}.aivl")), source).unwrap();
    }
    dir
}

#[test]
fn nested_fields_substitute_generic_arguments_and_preserve_nominal_identity() {
    let dir = records();
    for selector in ["request.owner.value", "domain.User"] {
        expect(
            &dir,
            "app.route",
            &["--from", selector, "--to", "request.owner.value.id"],
            &["remote_id(domain.User)->Int"],
        );
    }
    expect(
        &dir,
        "app.route",
        &["--from", "local"],
        &["local_id(staff.User)->Int"],
    );
    expect(
        &dir,
        "app.route",
        &["--from", "request.owner.value.id"],
        &["increment(Int)->Int"],
    );
}

#[test]
fn unqualified_type_imports_accept_the_name_printed_in_the_signature() {
    let dir = project(
        "main = 0
identify user Person = user.id",
        "imports=['domain']\ncalls=[]\n[modules.domain]\n[modules.staff]",
    );
    fs::write(dir.path().join("src/domain.aivl"), "Person(id Int)").unwrap();
    fs::write(dir.path().join("src/staff.aivl"), "User(id Int)").unwrap();
    expect(
        &dir,
        "app.main",
        &["--from", "Person"],
        &["identify(Person)->Int"],
    );
    reject(&dir, "app.main", &["--from", "User"]);
}

#[test]
fn inaccessible_fields_and_invalid_selectors_are_diagnostics() {
    let dir = records();
    for flags in [
        ["--from", "request.owner.unknown"],
        ["--from", "request.token.secret"],
        ["--to", "Box"],
        ["--to", "List(Int, String)"],
        ["--args", "Result(Int, String"],
        ["--args", "Int,,String"],
    ] {
        reject(&dir, "app.route", &flags);
    }
}

#[test]
fn default_search_uses_each_named_input_and_empty_arguments_match_only_nullary_calls() {
    let dir = project(
        "main = 0
route x Int enabled Bool = x
increase n = n + 1
show label String enabled Bool = label
label text String = text
empty = False",
        "",
    );
    expect(
        &dir,
        "app.route",
        &[],
        &["increase(Int)->Int", "show(String,Bool)->String"],
    );
    reject(&dir, "app.main", &[]);
    expect(&dir, "app.main", &["--args", "()"], &["empty->Bool"]);
}

#[test]
fn ordered_inputs_and_return_share_candidate_bindings_but_caller_variables_stay_rigid() {
    let dir = project(
        "main = 0
route x y xs = choose(x, xs)
choose first rest = case rest
  [item, ..] -> item
  [] -> first
increase n = n + 1",
        "",
    );
    let choose = &["choose(a,List(a))->a"];
    for (args, required) in [("x,xs", "x"), ("String, List(String)", "String")] {
        expect(
            &dir,
            "app.route",
            &["--args", args, "--to", required],
            choose,
        );
    }
    for (args, required) in [
        ("y,xs", "y"),
        ("x,xs", "y"),
        ("x,xs", "Int"),
        ("xs,x", "x"),
        ("Int,List(String)", "Int"),
        ("String,List(String)", "Int"),
    ] {
        expect(
            &dir,
            "app.route",
            &["--args", args, "--to", required],
            &["none"],
        );
    }
    expect(&dir, "app.route", &["--args", "x,xs"], choose);
    expect(&dir, "app.route", &["--args", "y,xs"], &["none"]);
    expect(&dir, "app.route", &["--args", "x"], &["none"]);
    expect(&dir, "app.route", &["--to", "x"], choose);
    expect(&dir, "app.route", &["--from", "xs", "--to", "x"], choose);
    // No function of the project does it, and a fold ends with the type that it starts with.
    let fold = &["fold(List(a),b,f(b,a)->b)->b"];
    expect(&dir, "app.route", &["--from", "xs", "--to", "y"], fold);
}

#[test]
fn argument_commas_inside_a_type_belong_to_that_selector() {
    let dir = project(
        "main = 0
fallback result Result(Int, List(String)) text String = text",
        "",
    );
    expect(
        &dir,
        "app.main",
        &["--args", "Result(Int, List(String)), String"],
        &["fallback(Result(Int,List(String)),String)->String"],
    );
}

#[test]
fn tuple_types_in_printed_signatures_can_be_used_as_selectors() {
    let dir = project("main = 0", "imports=['aiv/json']");
    expect(
        &dir,
        "app.main",
        &["--args", "List(#(String,Value))"],
        &["json.obj(List(#(String,Value)))->Value"],
    );
}

#[test]
fn json_value_lists_only_the_four_concrete_inputs_accepted_by_the_checker() {
    let dir = project("main = 0", "imports=['aiv/json']");
    let out = discover(&dir, "app.main", &["--name", "value", "--json"]);
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        data,
        json!({
            "ok": true, "operation": "app.main",
            "functions": [
                {"operation":"aiv/json.value", "signature":"json.value(Bool)->Value"},
                {"operation":"aiv/json.value", "signature":"json.value(Int)->Value"},
                {"operation":"aiv/json.value", "signature":"json.value(String)->Value"},
                {"operation":"aiv/json.value", "signature":"json.value(Value)->Value"}
            ]
        })
    );
    expect(
        &dir,
        "app.main",
        &["--name", "json.value", "--args", "String", "--to", "Value"],
        &["json.value(String)->Value"],
    );
    for input in ["Float", "List(String)"] {
        expect(
            &dir,
            "app.main",
            &["--name", "value", "--from", input],
            &["none"],
        );
    }
}

#[test]
fn constructors_report_order_without_revealing_an_opaque_representation() {
    let dir = records();
    expect(
        &dir,
        "app.route",
        &["--name", "Request"],
        &["Request(owner Box(domain.User),token Token)->Request"],
    );
    expect(
        &dir,
        "app.route",
        &[
            "--name",
            "domain.User",
            "--args",
            "Int",
            "--to",
            "domain.User",
        ],
        &["domain.User(Int)->domain.User"],
    );
    expect(
        &dir,
        "app.route",
        &["--name", "domain.User", "--args", "String"],
        &["none"],
    );
    expect(&dir, "app.route", &["--name", "Token"], &["none"]);
    // Two modules declare User, so the name alone selects none.
    reject(&dir, "app.route", &["--name", "User"]);
    expect(
        &dir,
        "app.route",
        &["--name", "Box", "--args", "Int", "--to", "Box(String)"],
        &["none"],
    );
}

/// A name that no import gives is looked up in the rest of the project.
#[test]
fn a_function_of_a_module_that_is_not_imported_is_found_by_its_name() {
    let dir = project(
        "main = 0\nlabel n Int = n",
        "imports=['near']\ncalls=['any']\n[modules.near]\nexports=['size']\n[modules.price]\nexports=['size','total']
[modules.'old/price']\nexports=['total','loud']\nimports=['aiv/console']\ngrants=['Print']\n[modules.back]\nexports=['turn']\nimports=['app']\ncalls=['any']",
    );
    fs::create_dir(dir.path().join("src/old")).unwrap();
    for (module, source) in [
        ("near", "size n Int = n"),
        (
            "price",
            "size n Int = n\ntotal seats Int = seats * 8\nhidden n Int = n",
        ),
        (
            "old/price",
            "total name String = name\nloud!Print = print(\"a\")",
        ),
        ("back", "turn n Int = n"),
    ] {
        fs::write(dir.path().join(format!("src/{module}.aivl")), source).unwrap();
    }
    let lacks = |path: &str| format!("app does not import {path}.");
    let command = |path: &str| format!("aivk form modules/app imports+={path}");
    let add = |path: &str| format!("If the contract should allow it: {}", command(path));
    let find = |flags: &[&str], found: &[&str]| expect(&dir, "app.label", flags, found);
    find(
        &["--name", "total"],
        &[
            "old/price.total(String)->String",
            "price.total(Int)->Int",
            &lacks("old/price or price"),
            &add("old/price"),
            &add("price"),
        ],
    );
    find(
        &["--name", "price.total", "--args", "Int"],
        &["price.total(Int)->Int", &lacks("price"), &add("price")],
    );
    // What the module can call already comes first and alone.
    find(&["--name", "size"], &["near.size(Int)->Int"]);
    // Private, with an effect that label lacks, back in a circle, and nowhere.
    for name in ["hidden", "loud", "turn", "nothing"] {
        find(&["--name", name], &["none"]);
    }
    let out = discover(
        &dir,
        "app.label",
        &["--name", "total", "--to", "Int", "--json"],
    );
    let found: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(found["functions"], json!([]));
    assert_eq!(
        found["elsewhere"],
        json!([{"module":"price","signature":"price.total(Int)->Int","message":lacks("price"),"command":command("price")}])
    );
}

#[test]
fn nullary_and_record_error_constructors_are_verified_in_the_callers_scope() {
    let query = |name: &str, args: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args([
                "discover",
                "main.username",
                "../../examples/errors",
                "--name",
                name,
                "--args",
                args,
                "--json",
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let obj: Value = serde_json::from_slice(&out.stdout).unwrap();
        obj["functions"].clone()
    };
    assert_eq!(
        query("domain.Error", "String,String"),
        json!([{"operation":"domain.Error","signature":"domain.Error(field String,reason String)->SignupError"}])
    );
    assert_eq!(
        query("Missing", "()")[0]["signature"],
        "Missing->SignupError"
    );
    assert_eq!(query("domain.Error", "String"), json!([]));
}
