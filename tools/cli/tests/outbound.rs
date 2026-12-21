//! Check-time approval of outbound destinations. No socket is opened.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SECRET: &str = "synthetic-credential-7f3a";
const MANIFEST: &str = include_str!("../../../examples/outbound/aiv.toml");
const GATEWAY: &str = include_str!("../../../examples/outbound/src/gateway.aivl");
const MAIN: &str = include_str!("../../../examples/outbound/src/main.aivl");

fn project(manifest: &str, gateway: &str, main: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::write(dir.path().join("src/gateway.aivl"), gateway).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main).unwrap();
    dir
}

fn kit(root: &Path, args: &[&str]) -> Output {
    Command::new(KIT)
        .args(args)
        .arg(root)
        .env("PAYMENTS_TOKEN", SECRET)
        .output()
        .unwrap()
}

#[track_caller]
fn refused(manifest: &str, gateway: &str, main: &str, code: &str) -> String {
    let dir = project(manifest, gateway, main);
    let out = kit(dir.path(), &["check", "--json"]);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue["message"].as_str().unwrap().into()
}

#[track_caller]
fn swap(text: &str, from: &str, to: &str) -> String {
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    changed
}

#[test]
fn only_a_granted_operation_reaches_a_declared_call() {
    let ok = project(MANIFEST, GATEWAY, MAIN);
    let out = kit(ok.path(), &["check"]);
    assert!(out.status.success(), "{out:?}");

    // A declaration or an import alone is not a grant.
    let imported = swap(
        MANIFEST,
        r#"grants = ["Http<payments>"]"#,
        r#"imports = ["aiv/outbound/payments"]"#,
    );
    refused(&imported, GATEWAY, MAIN, "E301");
    // The operation must declare the effect, and so must its callers.
    let hidden = swap(
        GATEWAY,
        "charge key order amount currency!Http<payments>",
        "charge key order amount currency",
    );
    refused(MANIFEST, &hidden, MAIN, "E201");
    refused(
        MANIFEST,
        GATEWAY,
        &swap(MAIN, "Http<payments>,", ""),
        "E201",
    );
    // A caller cannot skip the gateway.
    let direct = swap(MAIN, "gateway.charge(", "payments.charge(");
    refused(MANIFEST, GATEWAY, &direct, "T001");
    // A template absent from the manifest has no function.
    let undeclared = swap(GATEWAY, "payments.lookup(key)", "payments.refund(key)");
    refused(MANIFEST, &undeclared, MAIN, "T001");
    // A misplaced input is a type error before it is a request.
    let shifted = swap(
        GATEWAY,
        "payments.charge(key,order,amount,currency)",
        "payments.charge(key,amount,order,currency)",
    );
    refused(MANIFEST, &shifted, MAIN, "T001");
    let short = swap(
        GATEWAY,
        "payments.charge(key,order,amount,currency)",
        "payments.charge(key,order,amount)",
    );
    refused(MANIFEST, &short, MAIN, "T001");
}

#[test]
fn source_and_grants_cannot_introduce_a_destination() {
    let grant = swap(
        MANIFEST,
        r#"["Http<payments>"]"#,
        r#"["Http<payments>", "Http<refunds>"]"#,
    );
    let message = refused(&grant, GATEWAY, MAIN, "N102");
    assert!(message.contains("operator"), "{message}");
    let import = swap(
        MANIFEST,
        r#""gateway"]"#,
        r#""gateway", "aiv/outbound/refunds"]"#,
    );
    refused(&import, GATEWAY, MAIN, "N102");
    let effect = swap(
        GATEWAY,
        "lookup key!Http<payments>",
        "lookup key!Http<payments>,Http<refunds>",
    );
    refused(MANIFEST, &effect, MAIN, "N102");
    let bare = swap(GATEWAY, "lookup key!Http<payments>", "lookup key!Http");
    refused(MANIFEST, &bare, MAIN, "P002");
    let general = swap(MANIFEST, r#"["Http<payments>"]"#, r#"["Http"]"#);
    refused(&general, GATEWAY, MAIN, "A008");
}

#[test]
fn a_destination_cannot_name_another_secret() {
    for env in [
        "AIV_DATABASE_URL",
        "AIV_ADMIN_DATABASE_URL",
        "AIV_OUTBOUND_CA_FILE",
        "ERL_FLAGS",
        "PATH",
        "HOME",
        "payments_token",
        SECRET,
    ] {
        let message = refused(
            &swap(MANIFEST, "PAYMENTS_TOKEN", env),
            GATEWAY,
            MAIN,
            "N101",
        );
        assert!(!message.contains(env), "{message}");
    }
}

#[test]
fn kit_output_never_contains_the_credential() {
    let dir = project(MANIFEST, GATEWAY, MAIN);
    let broken = project(MANIFEST, &swap(GATEWAY, "lookup(key)", "lookup(1)"), MAIN);
    let quiet = |args: &[&str], root: &Path, success: bool| {
        let out = kit(root, args);
        assert_eq!(out.status.success(), success, "{args:?} {out:?}");
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8(text).unwrap();
        assert!(
            !text.is_empty() && !text.contains(SECRET),
            "{args:?} {text}"
        );
        text
    };
    for args in [
        &["check", "--json"][..],
        &["inspect"],
        &["inspect", "--json"],
        &["context", "gateway", "--types", "--json"],
        &["describe", "gateway.charge", "--json"],
        &["discover", "gateway.charge", "--all", "--json"],
        &["teach", "gateway.charge", "--json"],
        &["focus", "gateway.charge"],
        &["ticket", "gateway.charge"],
        &["build"],
    ] {
        quiet(args, dir.path(), true);
    }
    for args in [&["check"][..], &["check", "--json"], &["run"]] {
        quiet(args, broken.path(), false);
    }
    // An operator can review what was approved, by name.
    let report: Value =
        serde_json::from_str(&quiet(&["inspect", "--json"], dir.path(), true)).unwrap();
    let approved = &report["outbound"]["payments"];
    assert_eq!(approved["host"], "localhost");
    assert_eq!(approved["secret_env"], "PAYMENTS_TOKEN");
    assert_eq!(approved["test_loopback"], true);
    assert_eq!(approved["calls"]["charge"]["method"], "POST");
    // A missing credential stops the host before the program starts.
    let out = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env_remove("PAYMENTS_TOKEN")
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("N103"));
}

/// The address rules are pure. Check them without a resolver or a socket.
#[test]
fn special_purpose_addresses_are_never_public() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("aiv_outbound.erl"),
        format!(
            "-module(aiv_outbound).\n-export([out_call/2, out_allowed/2, out_request/3]).\n{}",
            include_str!("../../../packages/outbound/client.hrl")
        ),
    )
    .unwrap();
    fs::write(dir.path().join("addresses.escript"), ADDRESSES).unwrap();
    let out = Command::new("escript")
        .arg("addresses.escript")
        .current_dir(dir.path())
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok\n");
}

const ADDRESSES: &str = r#"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, report]),
    {module, M} = code:load_binary(M, "aiv_outbound.erl", Beam),
    %% The first and last address of each refused range.
    Refused = [{0,0,0,0}, {0,255,255,255}, {10,0,0,0}, {10,255,255,255}, {100,64,0,0},
        {100,127,255,255}, {169,254,0,0}, {169,254,169,254}, {169,254,255,255}, {172,16,0,0},
        {172,31,255,255}, {192,0,0,0}, {192,0,0,255}, {192,0,2,1}, {192,88,99,1}, {192,168,0,0},
        {192,168,255,255}, {198,18,0,0}, {198,19,255,255}, {198,51,100,1}, {203,0,113,1},
        {224,0,0,1}, {239,255,255,255}, {240,0,0,1}, {255,255,255,255}],
    %% Their immediate neighbours stay reachable.
    Public = [{1,1,1,1}, {9,255,255,255}, {11,0,0,0}, {100,63,255,255}, {100,128,0,0},
        {128,0,0,1}, {126,255,255,255}, {169,253,255,255}, {169,255,0,0}, {172,15,255,255},
        {172,32,0,0}, {192,0,1,1}, {192,167,255,255}, {192,169,0,0}, {198,17,255,255},
        {198,20,0,0}, {203,0,112,1}, {203,0,114,1}, {223,255,255,255}],
    Loopback = [{127,0,0,0}, {127,0,0,1}, {127,255,255,255}],
    [false = M:out_allowed(A, false) || A <- Refused ++ Loopback],
    [true = M:out_allowed(A, false) || A <- Public],
    %% A test destination reaches loopback and nothing else.
    [false = M:out_allowed(A, true) || A <- Refused ++ Public],
    [true = M:out_allowed(A, true) || A <- Loopback],

    Plan = #{host => "pay.example.test", port => 443, method => "POST", path => ["/v1/", 1],
             headers => [{"idempotency-key", 2}], body => [{<<"amount">>, 3}]},
    Request = fun(Values) ->
        iolist_to_binary(M:out_request(Plan, Values, <<"synthetic-credential">>))
    end,
    <<"POST /v1/a%2F..%3Fb HTTP/1.1\r\nHost: pay.example.test\r\nConnection: close\r\n"
      "Accept: application/json\r\nAuthorization: Bearer synthetic-credential\r\n"
      "idempotency-key: k 1\r\nContent-Type: application/json\r\nContent-Length: 14\r\n\r\n"
      "{\"amount\":-12}">> = Request({<<"a/..?b">>, <<"k 1">>, -12}),
    Rejected = [{<<>>, <<"k">>, 1}, {<<".">>, <<"k">>, 1}, {<<"..">>, <<"k">>, 1},
        {binary:copy(<<"a">>, 257), <<"k">>, 1}, {<<"a">>, <<>>, 1}, {<<"a">>, <<" k">>, 1},
        {<<"a">>, <<"k\r\nHost: other">>, 1}, {<<"a">>, <<"k\n">>, 1}, {<<"a">>, <<"k", 0>>, 1},
        {<<"a">>, <<"caf", 195, 169>>, 1}, {<<"a">>, <<"k">>, <<255>>}],
    [refused = try Request(V) catch _:_ -> refused end || V <- Rejected],
    io:put_chars("ok\n").
"#;
