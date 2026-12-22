//! Contract files. The Kit writes a form from its definition and refuses a
//! hole or any change to it. A shape declares the provider's data and the
//! recorded samples judge it. A seal holds what an operator approved. No socket
//! is opened. `outbound_tls` and `delivery_postgres` run the live outcomes from
//! the same kinds of file.
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FORM: &str = "contracts/gateway.form";
const CHARGE: &str = "contracts/gateway.charge.form";
const SEARCH: &str = "contracts/gateway.search.form";
const SHAPE: &str = "contracts/gateway.shape";
const SEAL: &str = "contracts/gateway.seal";
const SAMPLES: &str = "samples/gateway.toml";

macro_rules! example {
    ($($file:literal),*) => {
        [$(($file, include_str!(concat!("../../../examples/gateway/", $file)))),*]
    };
}
const FILES: [(&str, &str); 10] = example![
    "aiv.toml",
    "src/payment.aivl",
    "src/domain.aivl",
    "src/adapter.aivl",
    "samples/gateway.toml",
    "contracts/gateway.form",
    "contracts/gateway.charge.form",
    "contracts/gateway.search.form",
    "contracts/gateway.shape",
    "contracts/gateway.seal"
];

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    for name in ["src", "samples", "contracts"] {
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    for (file, text) in FILES {
        fs::write(dir.path().join(file), text).unwrap();
    }
    dir
}

#[track_caller]
fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(root.join(file)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    fs::write(root.join(file), changed).unwrap();
}

fn kit(args: &[&str], root: &Path) -> Output {
    Command::new(KIT).args(args).arg(root).output().unwrap()
}

#[track_caller]
fn issue(root: &Path, code: &str) -> Value {
    let out = kit(&["check", "--json"], root);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue
}

#[track_caller]
fn said(root: &Path, code: &str) -> String {
    issue(root, code)["message"].as_str().unwrap().into()
}

#[track_caller]
fn seal(root: &Path) -> String {
    let out = kit(&["contract", "seal", "gateway"], root);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A refusal names the file, the line and the field, in its text and as data.
#[track_caller]
fn placed(root: &Path, code: &str, file: &str, line: usize, field: &str) -> String {
    let issue = issue(root, code);
    let message = issue["message"].as_str().unwrap();
    let start = format!("{file} · line {line} · {field} · ");
    assert!(message.starts_with(&start), "{message}");
    assert_eq!(
        issue["details"],
        json!({"file":file,"line":line,"field":field})
    );
    message.into()
}

#[track_caller]
fn refused(file: &str, from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
    let dir = project();
    edit(dir.path(), file, from, to);
    placed(dir.path(), code, file, line, field)
}

/// The text of a form before each value.
fn fixed(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.rsplit_once(" = ").map_or(line, |(fixed, _)| fixed))
        .collect()
}

#[test]
fn the_kit_writes_forms_that_do_not_build_until_they_are_filled() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("shop");
    assert!(kit(&["new"], &root).status.success());
    let create = |kind: &str, name: &str| kit(&["contract", kind, name], &root);
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    // A call belongs to a destination.
    let early = create("call", "gateway.charge");
    assert!(String::from_utf8_lossy(&early.stderr).starts_with("U000"));
    for (kind, name) in [
        ("outbound", "gateway"),
        ("call", "gateway.charge"),
        ("call", "gateway.search"),
    ] {
        let out = create(kind, name);
        assert!(out.status.success(), "{out:?}");
    }
    // Every field of the filled example is there, with the same text before its value.
    for (file, filled) in FILES.iter().filter(|(file, _)| file.ends_with(".form")) {
        assert_eq!(fixed(&read(file)), fixed(filled), "{file}");
    }
    let count = |file: &str, end: &str| read(file).lines().filter(|l| l.ends_with(end)).count();
    assert_eq!((count(FORM, " = ?"), count(FORM, " = none")), (3, 4));
    assert_eq!((count(CHARGE, " = ?"), count(CHARGE, " = none")), (3, 1));
    // The application already names the inputs of a call. The Kit fills that in.
    assert!(read(CHARGE).contains("inputs: Record | none = ChargeInput\n"));
    // The provider's data has no definition, so the Kit leaves it open.
    assert_eq!(read(SHAPE), "?\n");

    let message = placed(&root, "U001", FORM, 4, "host");
    assert!(message.contains("lowercase.dns.name"), "{message}");
    // The Kit never replaces what an author filled, and knows two kinds.
    let form = read(FORM);
    let again = create("outbound", "gateway");
    assert!(String::from_utf8_lossy(&again.stderr).starts_with("IO02"));
    assert_eq!(read(FORM), form);
    for (kind, name) in [
        ("inbound", "hooks"),
        ("outbound", "a.b"),
        ("call", "gateway"),
    ] {
        let out = create(kind, name);
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("U000"),
            "{out:?}"
        );
    }
    // A second destination gets its form while the first still has holes.
    assert!(create("outbound", "refunds").status.success());

    // Filled forms still wait for the provider's data.
    for file in [FORM, CHARGE, SEARCH] {
        let (_, filled) = FILES.iter().find(|(name, _)| *name == file).unwrap();
        fs::write(root.join(file), filled).unwrap();
    }
    placed(&root, "U001", SHAPE, 1, "shape");
}

#[test]
fn filled_contracts_report_what_the_manifest_reported() {
    let dir = project();
    let out = kit(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("8 outbound samples"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Unproven"));
    // Edition 4 wrote the same destination in aiv.toml. Only the names that
    // keep two inputs apart are new.
    let inspect = |root: &Path| -> Value {
        let out = kit(&["inspect", "--json"], root);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let old = inspect(Path::new("../../examples/payments"));
    let mut report = inspect(dir.path());
    let calls = &mut report["outbound"]["gateway"]["calls"];
    let distinct = calls["charge"].as_object_mut().unwrap().remove("distinct");
    assert_eq!(
        distinct.unwrap(),
        json!({"key":"Ticket","order":"Order","delivery":"Ticket"})
    );
    calls["search"].as_object_mut().unwrap().remove("distinct");
    assert_eq!(report, old);
    assert_eq!(
        report["outbound"]["gateway"]["calls"]["charge"]["method"],
        "POST"
    );
    for args in [
        &["context", "adapter", "--types", "--json"][..],
        &["describe", "adapter.charged", "--json"],
        &["build"],
    ] {
        let out = kit(args, dir.path());
        assert!(out.status.success(), "{args:?} {out:?}");
    }
}

#[test]
fn each_change_to_a_form_names_its_field_and_line() {
    let hole = refused(FORM, "= 3000", "= ?", "U001", 6, "timeout_ms");
    assert!(hole.contains("Replace ? with 1..60000"), "{hole}");
    refused(CHARGE, "= Charge\n", "= ?\n", "U001", 9, "reply");
    let renamed = refused(FORM, "host:", "hostname:", "U002", 4, "hostname");
    assert!(
        renamed.contains("The field on this line is host"),
        "{renamed}"
    );
    refused(CHARGE, "refuse:", "reject:", "U002", 11, "reject");
    let extra = refused(FORM, "port:", "retries: 3\nport:", "U002", 5, "retries");
    assert!(extra.contains("Remove this line"), "{extra}");
    let line = "max_bytes: 1..1048576 = 16384\n";
    let missing = refused(FORM, line, "", "U002", 7, "max_bytes");
    assert!(
        missing.contains("Insert this line: max_bytes: 1..1048576 = VALUE"),
        "{missing}"
    );
    // A form holds no declaration and a shape holds no value.
    let text = "record Charge\nreply:";
    let declared = refused(CHARGE, "reply:", text, "U002", 9, "record");
    assert!(declared.contains("never a declaration"), "{declared}");
    let text = "host: localhost\nset Status";
    let value = refused(SHAPE, "set Status", text, "U004", 4, "host");
    assert!(value.contains("holds data only"), "{value}");
    // A value outside what the field accepts, without repeating the value.
    let secret = "= synthetic credential";
    let value = refused(FORM, "= GATEWAY_KEY", secret, "U003", 8, "secret_env");
    assert!(!value.contains("synthetic"), "{value}");
}

/// A reply that the product must not understand, with a key of its own.
const RISKY: &str = "[charge.review]\nexpect = \"Unknown\"\nstatus = 200\nbody = '{\"status\":\"review\",\"risk\":\"high\"}'\n\n[charge.declined]";

#[test]
fn a_shape_equals_what_the_samples_show() {
    let changed = |file: &str, from: &str, to: &str| {
        let dir = project();
        edit(dir.path(), file, from, to);
        dir
    };
    // Declared and never shown: a text, a field and an unread key.
    let failed = changed(SAMPLES, "\"status\":\"failed\"", "\"status\":\"succeeded\"");
    let message = placed(failed.path(), "U005", SHAPE, 6, "Status.failed");
    assert!(message.contains("arrives as Unknown"), "{message}");
    let field = "  amount Int\n  reason Result(String, Nil) at failure.code\n";
    let reason = changed(SHAPE, "  amount Int\n", field);
    placed(reason.path(), "U005", SHAPE, 12, "Charge.reason");
    let stale = changed(SHAPE, "object, metadata", "object, livemode, metadata");
    placed(stale.path(), "U005", SHAPE, 14, "Charge.livemode");
    // Shown and never declared, also inside an item of a list.
    let silent = changed(SHAPE, "  object, metadata.delivery unread\n", "");
    let message = placed(silent.path(), "U005", SHAPE, 8, "Charge");
    assert!(
        message.contains("add this line under the record: metadata.delivery, object unread"),
        "{message}"
    );
    let item = changed(
        SAMPLES,
        "{\"data\":[{\"id\":",
        "{\"data\":[{\"refunded\":true,\"id\":",
    );
    let message = placed(item.path(), "U005", SHAPE, 8, "Charge");
    assert!(message.contains("search.one"), "{message}");
    // An input that no recorded request states.
    let unsent = changed(SAMPLES, "amount=1250&currency=eur", "currency=eur");
    placed(unsent.path(), "U005", SHAPE, 25, "ChargeInput.amount");
    // A reply that the product must not understand proves nothing about the shape.
    let unknown = changed(SAMPLES, "[charge.declined]", RISKY);
    assert!(kit(&["check"], unknown.path()).status.success());
    // All differences arrive in one answer.
    let both = changed(SHAPE, "object, metadata", "livemode, metadata");
    assert_eq!(
        issue(both.path(), "U005")["issues"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn a_shape_without_a_sample_is_reported_as_unproven() {
    let dir = project();
    fs::remove_dir_all(dir.path().join("samples")).unwrap();
    // The operator approved the shape with its samples. Only a new seal lets them go.
    issue(dir.path(), "U007");
    seal(dir.path());
    let out = kit(&["check", "--json"], dir.path());
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let all = [
        "Status",
        "Charge",
        "Page",
        "ApiError",
        "ChargeInput",
        "SearchInput",
    ];
    assert_eq!(report["unproven"], json!({SHAPE: all}));
    for command in ["check", "build"] {
        let out = kit(&[command], dir.path());
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && said.contains(&format!("Unproven · {SHAPE} · Status, Charge")),
            "{out:?}"
        );
    }
}

#[test]
fn a_destination_has_one_declaration_and_the_folder_holds_only_contracts() {
    let dir = project();
    let table = "\n[outbound.gateway]\nhost = 'pay.example.test'\ntimeout_ms = 1\nmax_bytes = 1\n[outbound.gateway.calls]\n";
    let twice = format!("{}{table}", FILES[0].1);
    fs::write(dir.path().join("aiv.toml"), twice).unwrap();
    let message = said(dir.path(), "U000");
    assert!(message.contains("[outbound.gateway]"), "{message}");

    for file in [
        "notes.md",
        "gateway.contract",
        "gateway.charge.shape",
        "gateway.a.b.form",
        "2gateway.form",
    ] {
        let dir = project();
        fs::write(dir.path().join("contracts").join(file), "notes").unwrap();
        let message = said(dir.path(), "U000");
        assert!(
            message.starts_with(&format!("contracts/{file}")),
            "{message}"
        );
    }

    // The header states the kind, and the name of the file agrees with it.
    let dir = project();
    edit(dir.path(), CHARGE, "form call", "form outbound");
    let message = said(dir.path(), "U000");
    assert!(
        message.starts_with(&format!("{CHARGE} · line 1 · ")),
        "{message}"
    );

    // Each file of a destination needs the others.
    for (gone, code) in [(FORM, "U000"), (SHAPE, "U000"), (CHARGE, "U004")] {
        let dir = project();
        fs::remove_file(dir.path().join(gone)).unwrap();
        issue(dir.path(), code);
    }
    // Without any of them the import has no destination, as in Edition 4.
    let dir = project();
    fs::remove_dir_all(dir.path().join("contracts")).unwrap();
    issue(dir.path(), "N102");
}

#[test]
fn a_change_of_authority_waits_for_a_new_seal() {
    // Each value that lets something out, wherever the project states it.
    for (file, from, to, line, field) in [
        (FORM, "= localhost", "= pay.example.test", Some(4), "host"),
        (FORM, "= 16384", "= 32768", Some(7), "max_bytes"),
        (FORM, "= GATEWAY_KEY", "= OTHER_KEY", Some(8), "secret_env"),
        (FORM, "= true", "= false", Some(9), "test_loopback"),
        (FORM, "\"2026-11-01\"", "\"2026-12-01\"", Some(11), "fixed"),
        (
            SHAPE,
            "  key Ticket header idempotency-key\n  amount Int\n  currency String\n  order Order at metadata.order\n  delivery Ticket at metadata.delivery\n",
            // Both are tickets, so only the seal sees that they change places.
            "  delivery Ticket at metadata.delivery\n  amount Int\n  currency String\n  order Order at metadata.order\n  key Ticket header idempotency-key\n",
            Some(24),
            "ChargeInput.delivery",
        ),
        (
            "aiv.toml",
            "stage=Pending",
            "stage=Unknown",
            None,
            "dispatch.on",
        ),
    ] {
        let dir = project();
        edit(dir.path(), file, from, to);
        // The version is a value of the recorded request too.
        if field == "fixed" {
            edit(dir.path(), SAMPLES, "2026-11-01", "2026-12-01");
        }
        let issue = issue(dir.path(), "U006");
        assert_eq!(
            issue["details"],
            json!({"file":file,"line":line,"field":field}),
            "{issue}"
        );
        let build = kit(&["build"], dir.path());
        assert!(String::from_utf8_lossy(&build.stderr).starts_with("U006"));
        assert!(!dir.path().join("build").exists());
        // Reading the program needs no approval.
        assert!(kit(&["context", "adapter"], dir.path()).status.success());
        seal(dir.path());
        let sealed = kit(&["check"], dir.path());
        // A sample that states the old request is still evidence against it.
        let said = String::from_utf8_lossy(&sealed.stderr).to_string();
        assert!(
            sealed.status.success() || said.starts_with("N104"),
            "{said}"
        );
    }

    // A new call, and one that is gone.
    let dir = project();
    let root = dir.path();
    fs::copy(root.join(SEARCH), root.join("contracts/gateway.again.form")).unwrap();
    edit(
        root,
        "contracts/gateway.again.form",
        "SearchInput",
        "AgainInput",
    );
    edit(
        root,
        SHAPE,
        "record SearchInput",
        "record AgainInput\n  delivery Ticket path\n\nrecord SearchInput",
    );
    let added = said(root, "U006");
    for name in ["again.method", "again.path", "AgainInput.delivery"] {
        assert!(
            added.contains(&format!("· {name} · Not in the seal")),
            "{added}"
        );
    }
    let changes = seal(root);
    assert!(
        changes.contains("\n  + again.path /v1/charges?delivery={delivery}\n"),
        "{changes}"
    );
    assert!(!changes.contains("host"), "{changes}");
    fs::remove_file(root.join("contracts/gateway.again.form")).unwrap();
    edit(
        root,
        SHAPE,
        "record AgainInput\n  delivery Ticket path\n\n",
        "",
    );
    let gone = said(root, "U006");
    assert!(
        gone.starts_with(&format!("{SEAL} · line ")) && gone.contains("again.path"),
        "{gone}"
    );
}

/// The trial that a contract in aiv.toml lets through: every exchange of two
/// different arguments of a payment.
#[test]
fn no_two_inputs_of_a_call_can_change_places() {
    let build = |arguments: &[&str]| format!("gateway.ChargeInput({})", arguments.join(","));
    let given = [
        "gateway.Ticket(key)",
        "p.amount",
        "p.currency",
        "gateway.Order(p.order)",
        "gateway.Ticket(key)",
    ];
    let mut tried = 0;
    for i in 0..given.len() {
        for j in i + 1..given.len() {
            if given[i] == given[j] {
                continue;
            }
            let mut swapped = given;
            swapped.swap(i, j);
            let dir = project();
            edit(
                dir.path(),
                "src/adapter.aivl",
                &build(&given),
                &build(&swapped),
            );
            issue(dir.path(), "T001");
            tried += 1;
        }
    }
    assert_eq!(tried, 9);
    // A text without its type is refused too.
    let dir = project();
    edit(
        dir.path(),
        "src/adapter.aivl",
        "gateway.Order(p.order)",
        "p.order",
    );
    issue(dir.path(), "T001");

    // The shape cannot leave two of them alike, and names each at once.
    let dir = project();
    edit(dir.path(), SHAPE, "key Ticket header", "key String header");
    edit(dir.path(), SHAPE, "order Order at", "order String at");
    let issue = issue(dir.path(), "U008");
    assert_eq!(issue["issues"].as_array().unwrap().len(), 2, "{issue}");
    assert_eq!(issue["details"]["field"], "ChargeInput.currency");
}

/// Edition 4 has no such key and gains none.
#[test]
fn the_manifest_declares_no_distinct_inputs() {
    let dir = tempdir().unwrap();
    let example = Path::new("../../examples/payments");
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["src/adapter.aivl", "src/domain.aivl", "src/payment.aivl"] {
        fs::copy(example.join(file), dir.path().join(file)).unwrap();
    }
    let manifest = fs::read_to_string(example.join("aiv.toml")).unwrap();
    let table = "\n[outbound.gateway.calls.charge.distinct]\norder = 'Order'\n";
    fs::write(dir.path().join("aiv.toml"), manifest + table).unwrap();
    assert!(said(dir.path(), "N101").contains("newtype"));
}

/// The dispatcher's own check of a request that a program built.
#[cfg(unix)]
#[test]
fn the_queue_unwraps_only_the_declared_type() {
    let dir = tempdir().unwrap();
    let main = r#"#!/usr/bin/env escript
%%! -noinput
-mode(compile).
-compile(nowarn_unused_function).
main([]) ->
    Kinds = [{own,ticket,string},int,string],
    Read = fun(Input) -> try delivery_input(call_input,Kinds,Input) catch _:_ -> refused end end,
    io:format("~0p", [[Read({call_input,First,1,<<"eur">>})
        || First <- [{ticket,<<"t">>},{order,<<"t">>},<<"t">>,{ticket,1},{ticket,{ticket,<<"t">>}}]]]).
"#;
    let host = main.to_owned() + include_str!("../../../packages/server/apply.hrl");
    let script = dir.path().join("host.escript");
    fs::write(&script, host).unwrap();
    let out = Command::new("escript").arg(script).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r#"[{call_input,<<"t">>,1,<<"eur">>},refused,refused,refused,refused]"#
    );
}

#[test]
fn a_change_of_shape_needs_no_seal() {
    let dir = project();
    let root = dir.path();
    let digest = |root: &Path| -> Value {
        let out = kit(&["check", "--json"], root);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let before = digest(root);
    // What comes back: a field, a kept header and a status.
    edit(
        root,
        SHAPE,
        "object, metadata.delivery unread",
        "object unread\n  delivery Result(String, Nil) at metadata.delivery",
    );
    edit(root, FORM, "= request-id", "= none");
    edit(root, CHARGE, "= 400, 402", "= 400, 402, 409");
    // More evidence, and other spacing in the file.
    edit(
        root,
        SAMPLES,
        "[charge.declined]",
        &format!("# A comment.\n\n{RISKY}"),
    );
    let after = digest(root);
    assert_eq!(before["authority"], after["authority"]);
    assert_eq!(after["unsealed"], json!({SAMPLES: ["charge.review"]}));
    // A set that an input carries is what the program can send.
    edit(
        root,
        SHAPE,
        "  currency String\n  order Order at metadata.order\n  delivery",
        "  currency Status\n  order Order at metadata.order\n  delivery",
    );
    let out = kit(&["check"], root);
    assert!(!out.status.success(), "{out:?}");
}

#[test]
fn only_the_kit_writes_a_seal() {
    let dir = project();
    let root = dir.path();
    // The contract and the seal changed together by hand.
    edit(root, FORM, "= localhost", "= pay.example.test");
    edit(root, SEAL, "host localhost", "host pay.example.test");
    assert!(said(root, "U006").contains("it was edited"));
    let changes = seal(root);
    assert!(
        changes.contains("authority ") && changes.contains("+ host pay.example.test"),
        "{changes}"
    );

    let dir = project();
    let root = dir.path();
    fs::remove_file(root.join(SEAL)).unwrap();
    assert!(said(root, "U006").contains("nobody has approved"));
    seal(root);
    assert_eq!(fs::read_to_string(root.join(SEAL)).unwrap(), FILES[9].1);
    assert!(seal(root).starts_with("Unchanged"));

    // A recording and the line that it proves, removed together.
    edit(root, SAMPLES, "[charge.failed]", "[charge.gone]");
    let lost = said(root, "U007");
    assert!(
        lost.starts_with(&format!("{SAMPLES} · charge.failed · ")),
        "{lost}"
    );

    // The mark names the definition that wrote a form, and its headings say
    // which values the seal covers.
    refused(CHARGE, "form call 5", "form call 6", "U002", 1, "form");
    refused(CHARGE, "sealed\n", "", "U002", 6, "open");
    let moved = "= /v1/charges\n\nopen\n";
    refused(CHARGE, moved, "= /v1/charges\n", "U002", 6, "inputs");
}

/// The queue refuses before it reads a credential or reaches a database.
#[cfg(feature = "server")]
#[test]
fn a_delivering_pass_needs_the_seal() {
    let dir = project();
    let dispatch = |extra: &[&str]| {
        let out = Command::new(KIT)
            .arg("dispatch")
            .arg(dir.path())
            .args(["--postgres", "payments"])
            .args(extra)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let sealed = dispatch(&[]);
    assert!(sealed.contains("N103"), "{sealed}");
    edit(dir.path(), FORM, "= localhost", "= pay.example.test");
    let changed = dispatch(&[]);
    assert!(changed.contains("U006"), "{changed}");
    // An operator can still look while a change waits.
    let status = dispatch(&["--status"]);
    assert!(!status.contains("U006"), "{status}");
}
