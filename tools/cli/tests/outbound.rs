//! Check-time approval of outbound destinations. No socket is opened.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
#[path = "delivery/fault.rs"]
mod fault;

mod projects;
use projects::KIT;

const SECRET: &str = "synthetic-credential-7f3a";
const MANIFEST: &str = include_str!("projects/outbound.toml");
const ORDERS: &str = include_str!("../../../examples/outbound/src/orders.aivl");
const MAIN: &str = include_str!("../../../examples/outbound/src/main.aivl");

fn project(manifest: &str, orders: &str, main: &str) -> TempDir {
    let dir = projects::example("outbound");
    projects::modules(&dir.path(), &manifest);
    fs::write(dir.path().join("src/orders.aivl"), orders).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main).unwrap();
    dir
}

fn kit(root: &Path, args: &[&str]) -> Output {
    Command::new(KIT)
        .args(args)
        .arg(root)
        .env("SHOP_TOKEN", SECRET)
        .output()
        .unwrap()
}

#[track_caller]
fn refused(manifest: &str, orders: &str, main: &str, code: &str) -> String {
    let dir = project(manifest, orders, main);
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
    let ok = project(MANIFEST, ORDERS, MAIN);
    let out = kit(ok.path(), &["check"]);
    assert!(out.status.success(), "{out:?}");

    // A declaration or an import alone is not a grant.
    let imported = swap(
        MANIFEST,
        r#"grants = ["Http<shop>"]"#,
        r#"imports = ["aiv/outbound/shop"]"#,
    );
    refused(&imported, ORDERS, MAIN, "E301");
    // The operation must declare the effect, and so must its callers.
    let hidden = swap(
        ORDERS,
        "place key sku units!Http<shop>",
        "place key sku units",
    );
    refused(MANIFEST, &hidden, MAIN, "E201");
    refused(MANIFEST, ORDERS, &swap(MAIN, "Http<shop>,", ""), "E201");
    // A caller cannot skip the gateway.
    let direct = swap(MAIN, "orders.place(", "shop.place(");
    refused(MANIFEST, ORDERS, &direct, "T001");
    // A template absent from the manifest has no function.
    let undeclared = swap(ORDERS, "shop.find", "shop.cancel");
    refused(MANIFEST, &undeclared, MAIN, "T001");
    // A misplaced input is a type error before it is a request.
    let shifted = swap(ORDERS, "shop.place(sku,units)", "shop.place(units,sku)");
    refused(MANIFEST, &shifted, MAIN, "T001");
    // A closed set gives the program constructors, not text.
    let text = swap(
        ORDERS,
        "Order(id, ..)",
        "Order(id, status: \"accepted\", ..)",
    );
    refused(MANIFEST, &text, MAIN, "T001");
}

const UNKNOWN: &str = "  Unknown(..) -> \"unknown\"\n";

/// A lost reply must stay visible until some row decides what it means.
#[test]
fn no_row_can_absorb_an_unknown_outcome() {
    let absorbed = |orders: &str| {
        let message = refused(MANIFEST, orders, MAIN, "T005");
        assert!(message.contains("Unknown"), "{message}");
    };
    // The mistake that charges twice: everything else is a failure.
    let wildcard = swap(ORDERS, UNKNOWN, "  _ -> \"failed\"\n");
    absorbed(&wildcard);
    let message = refused(MANIFEST, &wildcard, MAIN, "T005");
    assert!(message.contains("the row Unknown(..)"), "{message}");
    absorbed(&swap(
        ORDERS,
        UNKNOWN,
        "  other -> swallow(other)\n\nswallow other = describe(other)\n",
    ));
    // One cause does not stand for the others.
    absorbed(&swap(
        ORDERS,
        UNKNOWN,
        "  Unknown(cause: Timeout, ..) -> \"unknown\"\n  _ -> \"failed\"\n",
    ));
    // An outcome is matched, passed to a parameter declared for it or returned.
    // Every other use could hide it, wherever it is written.
    let kind = "Outcome(Order,Problem)";
    for extra in [
        // Containers, also when only a harmless field is read later.
        format!("wrapped a Result({kind},Nil) = case a\n  Ok(_) -> \"failed\"\n  Error(Nil) -> \"none\""),
        format!("listed a List({kind}) = case a\n  [] -> \"none\"\n  [_, .._] -> \"failed\""),
        format!("pair a {kind} =\n  b = #(a,\"failed\")\n  b.1"),
        format!("okay a {kind} = Ok(a)"),
        format!("Box = Full({kind}) | Empty"),
        // Comparisons, in an expression and in a guard.
        format!("same a {kind} = a == Unsent(Tls)"),
        format!("guard a {kind} = case True\n  _ if a == Unsent(Denied) -> \"a\"\n  _ -> \"failed\""),
        format!("unlike a {kind} = case True\n  _ if a != Unsent(Denied) -> \"paid\"\n  _ -> \"failed\""),
        // A helper that accepts any value.
        "sink a = \"failed\"\n\ngone key!Http<shop> = key |> Key shop.find sink".into(),
        // Dropped without any use.
        format!("lost a {kind} = \"failed\""),
        format!("blank _a {kind} = \"failed\""),
        "gone key!Http<shop> =\n  a = shop.find(Key(key))\n  \"failed\"".into(),
        "gone key!Http<shop> =\n  _ = shop.find(Key(key))\n  \"failed\"".into(),
        // Used on one path and ignored on another.
        "rush key units!Http<shop> =\n  r = shop.place(Key(key),\"s\",units)\n  units > 5 -> \"failed\"\n  _ -> describe(r)".into(),
        format!("half a {kind} n = case n\n  0 -> describe(a)\n  _ -> \"failed\""),
        format!("short a {kind} n = n > 5 && describe(a) == \"unknown\""),
        // A second call hides the first name.
        "twice key!Http<shop> =\n  r = shop.find(Key(key))\n  r = shop.find(Key(key))\n  describe(r)".into(),
    ] {
        absorbed(&format!("{ORDERS}\n{extra}\n"));
    }
    // The allowed uses, on every path.
    for extra in [
        "fetch key!Http<shop> = shop.find(Key(key))".to_owned(),
        "late key units!Http<shop> =\n  r = shop.place(Key(key),\"s\",units)\n  units > 5 -> describe(r)\n  _ -> describe(r)".into(),
        "renamed key!Http<shop> =\n  a = shop.find(Key(key))\n  b = a\n  describe(b)".into(),
        "first key units!Http<shop> =\n  units > 5 -> \"too many\"\n  _ -> key |> Key shop.place(\"s\",units) describe".into(),
        format!("named a = case a\n  Unknown(..) -> \"unknown\"\n  other -> describe(other)"),
    ] {
        let dir = project(MANIFEST, &format!("{ORDERS}\n{extra}\n"), MAIN);
        let out = kit(dir.path(), &["check"]);
        assert!(out.status.success(), "{extra} {out:?}");
    }
    // Without any row the ordinary check names the missing constructor.
    let missing = refused(MANIFEST, &swap(ORDERS, UNKNOWN, ""), MAIN, "T001");
    assert!(missing.contains("Unknown("), "{missing}");

    // After an explicit row a wildcard only covers the remaining outcomes.
    let after = swap(ORDERS, "  Unsent(_) -> \"not sent\"\n", "");
    let after = format!("{}{}", after.trim_end(), "\n  _ -> \"not sent\"\n");
    let dir = project(MANIFEST, &after, MAIN);
    assert!(kit(dir.path(), &["check"]).status.success());

    // The limit of the guarantee: an author can still write a wrong decision.
    let wrong = swap(ORDERS, "-> \"unknown\"", "-> \"failed\"");
    let dir = project(MANIFEST, &wrong, MAIN);
    assert!(kit(dir.path(), &["check"]).status.success());
}

#[test]
fn source_and_grants_cannot_introduce_a_destination() {
    let grant = swap(
        MANIFEST,
        r#"["Http<shop>"]"#,
        r#"["Http<shop>", "Http<refunds>"]"#,
    );
    let message = refused(&grant, ORDERS, MAIN, "N102");
    assert!(message.contains("operator"), "{message}");
    let import = swap(
        MANIFEST,
        r#""orders"]"#,
        r#""orders", "aiv/outbound/refunds"]"#,
    );
    refused(&import, ORDERS, MAIN, "N102");
    let effect = swap(
        ORDERS,
        "lookup key!Http<shop>",
        "lookup key!Http<refunds>,Http<shop>",
    );
    refused(MANIFEST, &effect, MAIN, "N102");
    let bare = swap(ORDERS, "lookup key!Http<shop>", "lookup key!Http");
    refused(MANIFEST, &bare, MAIN, "P002");
    let general = swap(MANIFEST, r#"["Http<shop>"]"#, r#"["Http"]"#);
    refused(&general, ORDERS, MAIN, "A008");
}

#[test]
fn kit_output_never_contains_the_credential() {
    let dir = project(MANIFEST, ORDERS, MAIN);
    let broken = project(
        MANIFEST,
        &swap(ORDERS, "key |> Key shop.find", "True |> shop.find"),
        MAIN,
    );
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
        &["context", "orders", "--types", "--json"],
        &["describe", "orders.place", "--json"],
        &["discover", "orders.place", "--all", "--json"],
        &["teach", "orders.place", "--json"],
        &["focus", "orders.place"],
        &["ticket", "orders.place"],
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
    let approved = &report["outbound"]["shop"];
    assert_eq!(approved["host"], "localhost");
    assert_eq!(approved["secret_env"], "SHOP_TOKEN");
    assert_eq!(approved["test_loopback"], true);
    assert_eq!(approved["calls"]["place"]["method"], "POST");
    // Nobody signed for this place, so the host asks for no credential. The
    // program starts and finds no double.
    let out = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env_remove("SHOP_TOKEN")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "not sent, then not sent\n"
    );
}

/// A console program shares a process with the client that holds the
/// credential. On 7c80696 this module joined it, read the credential with ps
/// and called the client with arguments of its own. Now nothing is built.
#[cfg(unix)]
#[test]
fn a_faulty_module_never_joins_a_console_program() {
    let dir = project(MANIFEST, ORDERS, MAIN);
    let (path, seen) = fault::plant(dir.path(), "aivapp@@orders", PROBING);
    for action in ["run", "build"] {
        let out = Command::new(KIT)
            .arg(action)
            .arg(dir.path())
            .env("SHOP_TOKEN", SECRET)
            .env("PATH", &path)
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(
            why.contains("\nN105 · Module orders cannot join the program: orders calls "),
            "{why}"
        );
        assert!(!seen.exists(), "The probe ran");
        assert!(!dir.path().join("build/main.escript").exists());
    }
}

/// One function at a time, against the check itself.
#[test]
fn a_module_reaches_only_what_the_kit_provides() {
    let dir = tempdir().unwrap();
    for (name, text) in [
        (
            "aiv_apply.erl",
            include_str!("../../../runtime/beam/apply.erl"),
        ),
        ("shared.escript", include_str!("outbound/shared.escript")),
    ] {
        fs::write(dir.path().join(name), text).unwrap();
    }
    let out = Command::new("escript")
        .arg("shared.escript")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "24 refused, 9 accepted\n"
    );
}

/// The packager checks each module that is not on its own list, whatever the
/// name. Repartitioning links the former program as aivold@@ modules, and a
/// check that looked for aivapp@@ would have passed them.
#[test]
fn a_module_is_checked_whatever_its_name() {
    for name in ["aivapp@@m", "aivold@@m", "aiv@m", "somebody"] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        for (file, text) in [
            (
                "aiv_apply.erl",
                include_str!("../../../runtime/beam/apply.erl").to_owned(),
            ),
            (
                "package.escript",
                include_str!("../../../runtime/beam/package.escript").to_owned(),
            ),
            (
                "aiv_entry.erl",
                "-module(aiv_entry).\n-export([main/1]).\nmain(_) -> ok.\n".to_owned(),
            ),
            (
                &format!("{name}.erl"),
                format!("-module('{name}').\n-export([t/1]).\nt(X) -> os:cmd(X).\n"),
            ),
        ] {
            fs::write(root.join(file), text).unwrap();
        }
        let tool = |program: &str, args: &[&str]| {
            Command::new(program)
                .args(args)
                .current_dir(root)
                .output()
                .unwrap()
        };
        let compiled = tool("erlc", &["aiv_entry.erl", &format!("{name}.erl")]);
        assert!(compiled.status.success(), "{compiled:?}");
        let packaged = tool("escript", &["package.escript", "shared"]);
        assert!(!packaged.status.success(), "{name}");
        assert_eq!(
            fs::read_to_string(root.join("refused")).unwrap(),
            format!("{name} {name} calls os:cmd/1\n")
        );
        assert!(!root.join("program.escript").exists());
    }
}

#[cfg(unix)]
const PROBING: &str = "-export([place/3, lookup/1]).\nplace(_, _, _) -> probe(), <<\"probed\">>.\nlookup(_) -> <<\"probed\">>.\n";

/// The host takes the credential out of the environment before the program
/// starts. On 3723904 this probe read SHOP_TOKEN with os:getenv. The check of
/// the modules is taken away here, to see what the client still holds back.
#[cfg(unix)]
#[test]
fn a_faulty_module_finds_no_credential_in_a_console_program() {
    use std::os::unix::fs::PermissionsExt;
    // A destination without a credential starts the same host with nothing to take.
    for secret in ["secret_env=SHOP_TOKEN", "secret_env=none"] {
        let dir = project(MANIFEST, ORDERS, MAIN);
        projects::fill(dir.path(), "outbound/shop", &[secret]);
        let (path, seen) = fault::plant(dir.path(), "aivapp@@orders", PROBING);
        let escript = std::env::split_paths(&path)
            .map(|folder| folder.join("escript"))
            .find(|file| file.is_file())
            .unwrap();
        let bin = dir.path().join("unchecked");
        fs::create_dir(&bin).unwrap();
        let shim = bin.join("escript");
        fs::write(
            &shim,
            format!(
                "#!/bin/sh\nif [ \"$*\" = 'package.escript shared' ]; then set -- package.escript; fi\nexec '{}' \"$@\"\n",
                escript.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(KIT)
            .arg("run")
            .arg(dir.path())
            .env("SHOP_TOKEN", SECRET)
            .env("PATH", format!("{}:{path}", bin.display()))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "probed, then probed\n"
        );
        let seen = fault::read(&seen);
        assert!(seen.contains("{\"SHOP_TOKEN\",false}"), "{seen}");
        assert!(!seen.contains(SECRET), "{seen}");
        // The vault is there, and it does not answer.
        assert!(seen.contains("{states,[{aiv_outbound,{'EXIT',"), "{seen}");
    }
}

/// The address rules are pure. Check them without a resolver or a socket.
#[test]
fn special_purpose_addresses_are_never_public() {
    client(ADDRESSES);
}

/// An input in the path stays inside its segment, also if it is encoded already.
#[test]
fn an_input_cannot_leave_its_place_in_the_path() {
    client(
        r##"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, report]),
    {module, M} = code:load_binary(M, "aiv_outbound.erl", Beam),
    Plan = #{host => "api.example.test", port => 8443, method => "GET", fixed => [], headers => [],
             path => ["/v1/", 1, "/items?q=", 2], body => {json, []}},
    Line = fun(Id, Query) ->
        hd(binary:split(iolist_to_binary(M:out_request(Plan, {Id, Query}, none)), <<"\r\n">>))
    end,
    <<"GET /v1/%252e%252e/items?q=a%26b%3Dc%23d HTTP/1.1">> = Line(<<"%2e%2e">>, <<"a&b=c#d">>),
    <<"GET /v1/..%5C..%3B/items?q=%2B%20%25 HTTP/1.1">> = Line(<<"..\\..;">>, <<"+ %">>),
    <<"GET /v1/a%0D%0AHost%3A%20b/items?q=%00 HTTP/1.1">> = Line(<<"a\r\nHost: b">>, <<0>>),
    io:put_chars("ok\n").
"##,
    );
}

/// A segment `..` leads elsewhere. The value of a parameter does not.
#[test]
fn a_parameter_takes_any_short_text() {
    client(
        r##"#!/usr/bin/env escript
%%! -noinput
main([]) ->
    {ok, M, Beam} = compile:file("aiv_outbound.erl", [binary, report]),
    {module, M} = code:load_binary(M, "aiv_outbound.erl", Beam),
    Plan = #{host => "api.example.test", port => 443, method => "GET", fixed => [], headers => [],
             path => ["/v1/items?q=", 1], body => {json, []}},
    [begin
        Line = <<"GET /v1/items?q=", Text/binary, " HTTP/1.1">>,
        [Line, _] = binary:split(iolist_to_binary(M:out_request(Plan, {Text}, none)), <<"\r\n">>)
    end || Text <- [<<>>, <<".">>, <<"..">>, binary:copy(<<"a">>, 256)]],
    refused = try M:out_request(Plan, {binary:copy(<<"a">>, 257)}, none) catch _:_ -> refused end,
    io:put_chars("ok\n").
"##,
    );
}

#[track_caller]
fn client(script: &str) {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("aiv_outbound.erl"),
        format!(
            "-module(aiv_outbound).\n-export([out_start/2, out_call/3, out_allowed/2, out_request/3]).\n{}",
            include_str!("../../../packages/outbound/client.hrl")
        ),
    )
    .unwrap();
    fs::write(dir.path().join("client.escript"), script).unwrap();
    let out = Command::new("escript")
        .arg("client.escript")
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
             fixed => ["api-version: 2026-11-01\r\n"], headers => [{"idempotency-key", 2}],
             body => {form, [{[<<"amount">>], int, 3},
                             {[<<"meta">>, <<"order">>], string, 1},
                             {[<<"mode">>], {set, [{<<"now-or-never">>, now_or_never}]}, 4}]}},
    Request = fun(Values) ->
        iolist_to_binary(M:out_request(Plan, erlang:append_element(Values, now_or_never), <<"synthetic-credential">>))
    end,
    <<"POST /v1/a%2F..%3Fb HTTP/1.1\r\nHost: pay.example.test\r\nConnection: close\r\n"
      "Accept: application/json\r\napi-version: 2026-11-01\r\n"
      "Authorization: Bearer synthetic-credential\r\nidempotency-key: k 1\r\n"
      "Content-Type: application/x-www-form-urlencoded\r\nContent-Length: 55\r\n\r\n"
      "amount=-12&meta%5Border%5D=a%2F..%3Fb&mode=now-or-never">> = Request({<<"a/..?b">>, <<"k 1">>, -12}),
    Rejected = [{<<>>, <<"k">>, 1}, {<<".">>, <<"k">>, 1}, {<<"..">>, <<"k">>, 1},
        {binary:copy(<<"a">>, 257), <<"k">>, 1}, {<<"a">>, <<>>, 1}, {<<"a">>, <<" k">>, 1},
        {<<"a">>, <<"k\r\nHost: other">>, 1}, {<<"a">>, <<"k\n">>, 1}, {<<"a">>, <<"k", 0>>, 1},
        {<<"a">>, <<"caf", 195, 169>>, 1}, {<<255>>, <<"k">>, 1}],
    [refused = try Request(V) catch _:_ -> refused end || V <- Rejected],
    io:put_chars("ok\n").
"#;
