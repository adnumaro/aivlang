//! Discovery compares checked types in the caller's scope.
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
    fs::write(
        dir.path().join("aiv.toml"),
        format!("edition=3\nentry='app'\n[modules.app]\nexports=['main']\n{policy}"),
    )
    .unwrap();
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
        "import domain as d
type User { User(id: Int) }
pub pure main() { 0 }
pure route(request: d.Request, local: User) { 0 }
pure remote_id(user: d.User) { user.id }
pure local_id(user: User) { user.id }
pure increment(n: Int) { n + 1 }",
        "imports=['domain']\n[modules.domain]",
    );
    fs::write(
        dir.path().join("src/domain.aivl"),
        "pub type User { User(id: Int) }
pub type Box(a) { Box(value: a) }
pub opaque type Token { Token(secret: Int) }
pub type Request { Request(owner: Box(User), token: Token) }",
    )
    .unwrap();
    dir
}

#[test]
fn nested_fields_substitute_generic_arguments_and_preserve_nominal_identity() {
    let dir = records();
    for selector in ["request.owner.value", "d.User"] {
        expect(
            &dir,
            "app.route",
            &["--from", selector, "--to", "request.owner.value.id"],
            &["remote_id(d.User)->Int"],
        );
    }
    expect(
        &dir,
        "app.route",
        &["--from", "local"],
        &["local_id(User)->Int"],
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
        "import domain.{type User as Person} as _
pub pure main() { 0 }
pure identify(user: Person) { user.id }",
        "imports=['domain']\n[modules.domain]",
    );
    fs::write(
        dir.path().join("src/domain.aivl"),
        "pub type User { User(id: Int) }",
    )
    .unwrap();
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
        ["--to", "d.Box"],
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
route x:Int enabled:Bool = x
increase n:Int = n + 1
show label:String enabled:Bool = label
label text:String = text
empty = false",
        "",
    );
    expect(
        &dir,
        "app.route",
        &[],
        &["increase(Int)->Int", "show(String,Bool)->String"],
    );
    reject(&dir, "app.main", &[]);
    expect(&dir, "app.main", &["--args", "()"], &["empty()->Bool"]);
}

#[test]
fn ordered_inputs_and_return_share_candidate_bindings_but_caller_variables_stay_rigid() {
    let dir = project(
        "pub pure main() { 0 }
pure route(x: a, y: b, xs: List(a)) { x }
pure choose(first: item, rest: List(item)) -> item { first }
pure increase(n: Int) { n + 1 }",
        "",
    );
    let choose = &["choose(item,List(item))->item"];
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
    expect(&dir, "app.route", &["--from", "xs", "--to", "y"], &["none"]);
}

#[test]
fn argument_commas_inside_a_type_belong_to_that_selector() {
    let dir = project(
        "pub pure main() { 0 }
pure fallback(result: Result(Int, List(String)), text: String) { text }",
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
        &["--args", "List(#(String,json.Value))"],
        &["json.obj(List(#(String,json.Value)))->json.Value"],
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
                {"operation":"aiv/json.value", "signature":"json.value(Bool)->json.Value"},
                {"operation":"aiv/json.value", "signature":"json.value(Int)->json.Value"},
                {"operation":"aiv/json.value", "signature":"json.value(String)->json.Value"},
                {"operation":"aiv/json.value", "signature":"json.value(json.Value)->json.Value"}
            ]
        })
    );
    expect(
        &dir,
        "app.main",
        &[
            "--name",
            "json.value",
            "--args",
            "String",
            "--to",
            "json.Value",
        ],
        &["json.value(String)->json.Value"],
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
        &["--name", "d.Request"],
        &["d.Request(owner:d.Box(d.User),token:d.Token)->d.Request"],
    );
    expect(
        &dir,
        "app.route",
        &["--name", "d.User", "--args", "Int", "--to", "d.User"],
        &["d.User(id:Int)->d.User"],
    );
    expect(
        &dir,
        "app.route",
        &["--name", "d.User", "--args", "String"],
        &["none"],
    );
    expect(&dir, "app.route", &["--name", "d.Token"], &["none"]);
    expect(&dir, "app.route", &["--name", "domain.User"], &["none"]);
    expect(
        &dir,
        "app.route",
        &["--name", "d.Box", "--args", "Int", "--to", "d.Box(String)"],
        &["none"],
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
        json!([{"operation":"domain.Error","signature":"domain.Error(field:String,reason:String)->domain.SignupError"}])
    );
    assert_eq!(
        query("domain.Missing", "()")[0]["signature"],
        "domain.Missing->domain.SignupError"
    );
    assert_eq!(query("domain.Error", "String"), json!([]));
}
