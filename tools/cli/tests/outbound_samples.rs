//! Compare an outbound contract with recorded provider replies. No socket is
//! opened. The verdict comes from the generated host module, so OTP is needed.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SHOP: &str = include_str!("../../../examples/outbound/aiv.toml");
const SHOP_SAMPLES: &str = include_str!("../../../examples/outbound/samples/shop.toml");
const GATEWAY: &str = include_str!("../../../examples/payments/aiv.toml");
const GATEWAY_SAMPLES: &str = include_str!("../../../examples/payments/samples/gateway.toml");

/// The sources of an example with another manifest and other sample files.
fn project(example: &str, manifest: &str, samples: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    for name in ["src", "samples"] {
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    let sources = Path::new("../../examples").join(example).join("src");
    for entry in fs::read_dir(sources).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), dir.path().join("src").join(entry.file_name())).unwrap();
    }
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (file, text) in samples {
        fs::write(dir.path().join("samples").join(file), text).unwrap();
    }
    dir
}

fn file(example: &str) -> &'static str {
    match example {
        "outbound" => "shop.toml",
        _ => "gateway.toml",
    }
}

#[track_caller]
fn passes(example: &str, manifest: &str, samples: &str) -> Value {
    let dir = project(example, manifest, &[(file(example), samples)]);
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[track_caller]
fn refused_files(example: &str, manifest: &str, samples: &[(&str, &str)]) -> String {
    let dir = project(example, manifest, samples);
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success(), "expected N104: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], "N104", "{issue}");
    issue["message"].as_str().unwrap().into()
}

#[track_caller]
fn refused(example: &str, manifest: &str, samples: &str) -> String {
    refused_files(example, manifest, &[(file(example), samples)])
}

#[track_caller]
fn swap(text: &str, from: &str, to: &str) -> String {
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    changed
}

fn one(call: &str, expect: &str, status: u16, body: &str) -> String {
    format!("[{call}.s]\nexpect = \"{expect}\"\nstatus = {status}\nbody = '''{body}'''\n")
}

/// The declaration reads a field that the provider does not send. Without
/// samples the project compiles and the first real reply is Unknown, after the
/// request already had its effect.
#[test]
fn a_declared_field_that_the_reply_lacks_fails_until_the_declaration_matches() {
    let wrong = swap(SHOP, "\"status:Status\"", "\"state:Status\"");
    let message = refused("outbound", &wrong, SHOP_SAMPLES);
    // The call, the sample and the first place where both disagree.
    let line = message.lines().next().unwrap();
    assert_eq!(
        line,
        "samples/shop.toml · find.shipped · expected Answered, the host decodes Unknown(Unexpected). The declaration reads \"state\" and the sample has no value there. Keys that the declaration does not read: \"status\"."
    );
    assert!(
        message.contains("samples/shop.toml · place.accepted · "),
        "{message}"
    );
    // Both expected Unknown samples and the refusal still land where they should.
    assert_eq!(message.lines().count(), 2, "{message}");

    // Nothing is packaged from that tree either.
    let dir = project("outbound", &wrong, &[("shop.toml", SHOP_SAMPLES)]);
    let out = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).starts_with("N104"),
        "{out:?}"
    );
    assert!(!dir.path().join("build").exists());

    // The same samples pass once the declaration says what the provider sends.
    assert_eq!(passes("outbound", SHOP, SHOP_SAMPLES)["samples"], 5);
}

#[test]
fn both_examples_carry_samples_that_pass() {
    for (example, count) in [("outbound", 5), ("payments", 7)] {
        let out = Command::new(KIT)
            .arg("check")
            .arg(Path::new("../../examples").join(example))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.ends_with(&format!(" · {count} outbound samples\n")),
            "{text}"
        );
    }
    assert_eq!(passes("payments", GATEWAY, GATEWAY_SAMPLES)["samples"], 7);
}

/// A project without samples is checked as before and needs no OTP for it.
#[test]
fn a_project_without_samples_reports_none() {
    let dir = project("outbound", SHOP, &[]);
    fs::remove_dir(dir.path().join("samples")).unwrap();
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report.get("samples").is_none(), "{report}");
}

/// An expected Unknown is a decision too. When a later declaration starts to
/// understand that reply, the sample says so.
#[test]
fn an_expected_unknown_fails_once_the_declaration_admits_the_reply() {
    let admitted = swap(
        SHOP,
        r#"["accepted", "shipped"]"#,
        r#"["accepted", "shipped", "backordered"]"#,
    );
    let message = refused("outbound", &admitted, SHOP_SAMPLES);
    assert_eq!(
        message,
        "samples/shop.toml · place.backordered · expected Unknown, the host decodes Answered. Status 200 is accepted and the body matches the declared reply."
    );
}

#[test]
fn the_diagnostic_names_the_first_place_that_disagrees() {
    let order = r#"{"id":"a","status":"accepted","units":2}"#;
    let big = format!(
        r#"{{"id":"{}","status":"accepted","units":2}}"#,
        "a".repeat(4096)
    );
    for (call, expect, status, body, fragment) in [
        (
            "place",
            "Answered",
            200,
            r#"{"id":"a","status":"accepted","units":"2"}"#,
            "Unknown(Unexpected). \"units\" is declared Int and the sample has a text.",
        ),
        (
            "place",
            "Answered",
            200,
            r#"{"id":"a","status":"accepted","units":2.5}"#,
            "\"units\" is declared Int and the sample has a number with a fraction.",
        ),
        (
            "place",
            "Answered",
            200,
            r#"{"id":"a","status":"lost","units":2}"#,
            "\"status\" is declared one of accepted, shipped and the sample has \"lost\".",
        ),
        (
            "place",
            "Answered",
            200,
            r#"{"id":null,"status":"accepted","units":2}"#,
            "The declaration reads \"id\" and the sample has no value there.",
        ),
        (
            "place",
            "Answered",
            200,
            r#"{"id":"a","id":"b","status":"accepted","units":2}"#,
            "The body is not one JSON value with distinct keys.",
        ),
        (
            "place",
            "Answered",
            200,
            "[1]",
            "The body is declared an object and the sample has a list.",
        ),
        (
            "place",
            "Answered",
            200,
            big.as_str(),
            "Unknown(TooLarge). The body has 4135 bytes and max_bytes is 4096.",
        ),
        (
            "place",
            "Answered",
            201,
            order,
            "Unknown(Status(201)). Status 201 is in neither accept nor refuse.",
        ),
        (
            "place",
            "Answered",
            409,
            r#"{"code":"duplicate"}"#,
            "expected Answered, the host decodes Refused. Status 409 is a declared refusal and the body matches the declared error.",
        ),
        (
            "place",
            "Refused",
            409,
            r#"{"error":"duplicate"}"#,
            "The declaration reads \"code\" and the sample has no value there. Keys that the declaration does not read: \"error\".",
        ),
        (
            "find",
            "Refused",
            404,
            r#"{"code":"missing"}"#,
            "Status 404 is in neither accept nor refuse.",
        ),
    ] {
        let message = refused("outbound", SHOP, &one(call, expect, status, body));
        assert!(
            message.starts_with(&format!(
                "samples/shop.toml · {call}.s · expected {expect}, "
            )),
            "{message}"
        );
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
    let charge = |status: &str, rest: &str| {
        format!(r#"{{"id":"c","status":"{status}","amount":1,"currency":"eur"{rest}}}"#)
    };
    let good = charge("succeeded", r#","metadata":{"order":"o"}"#);
    let page = format!(
        r#"{{"data":[{good},{}]}}"#,
        charge("processing", r#","metadata":{"order":"o"}"#)
    );
    for (call, expect, status, body, fragment) in [
        // A nested place, an outer key of another type and an item of a list.
        (
            "charge",
            "Answered",
            200,
            charge("succeeded", r#","metadata":{"delivery":"d"}"#),
            "The declaration reads \"metadata.order\" and the sample has no value there. Other keys there: \"delivery\".",
        ),
        (
            "charge",
            "Answered",
            200,
            charge("succeeded", r#","metadata":"o""#),
            "The declaration reads \"metadata.order\" and \"metadata\" holds a text.",
        ),
        (
            "search",
            "Answered",
            200,
            page,
            "\"data[1].status\" is declared one of succeeded, failed and the sample has \"processing\".",
        ),
        (
            "charge",
            "Refused",
            402,
            r#"{"error":{"code":"card_declined"}}"#.into(),
            "The declaration reads \"error.type\" and the sample has no value there. Other keys there: \"code\".",
        ),
        (
            "charge",
            "Unknown",
            402,
            r#"{"error":{"type":"card_error"}}"#.into(),
            "expected Unknown, the host decodes Refused. Status 402 is a declared refusal and the body matches the declared error.",
        ),
    ] {
        let message = refused("payments", GATEWAY, &one(call, expect, status, &body));
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
}

/// The manifest also approves where each input goes. Each change below still
/// compiles, and only a stated request can show that the provider expects
/// something else.
#[test]
fn a_stated_request_is_compared_with_the_one_the_host_builds() {
    for (example, manifest, from, to, issue) in [
        (
            "outbound",
            SHOP,
            "\"sku:String\"",
            "\"sku:String@item\"",
            "samples/shop.toml · place.accepted · request · Body field sku: the sample states \"sku-7\" and the host sends nothing there.",
        ),
        (
            "outbound",
            SHOP,
            "{ idempotency-key = \"key\" }",
            "{ idem-key = \"key\" }",
            "samples/shop.toml · place.accepted · request · Header idempotency-key: the sample states \"k-1001\" and the host sends nothing there.",
        ),
        (
            "outbound",
            SHOP,
            "path = \"/v1/orders\"\n",
            "path = \"/v2/orders\"\n",
            "samples/shop.toml · place.accepted · request · Path: the sample states \"/v1/orders\" and the host sends \"/v2/orders\".",
        ),
        (
            "outbound",
            SHOP,
            "/v1/orders/{key}",
            "/v1/orders?key={key}",
            "samples/shop.toml · find.shipped · request · Path: the sample states \"/v1/orders/k-1001\" and the host sends \"/v1/orders?key=k-1001\".",
        ),
        (
            "payments",
            GATEWAY,
            "2026-11-01",
            "2027-01-01",
            "samples/gateway.toml · charge.succeeded · request · Header gateway-version: the sample states \"2026-11-01\" and the host sends \"2027-01-01\".",
        ),
        (
            "payments",
            GATEWAY,
            "order:String@metadata.order\", \"delivery",
            "order:String@order\", \"delivery",
            "samples/gateway.toml · charge.succeeded · request · Body field metadata[order]: the sample states \"order-17\" and the host sends nothing there.",
        ),
        (
            "payments",
            GATEWAY,
            "body = \"form\"\n",
            "",
            "samples/gateway.toml · charge.succeeded · request · The stated body is not in the declared encoding, json.",
        ),
    ] {
        let samples = if example == "outbound" {
            SHOP_SAMPLES
        } else {
            GATEWAY_SAMPLES
        };
        assert_eq!(refused(example, &swap(manifest, from, to), samples), issue);
    }
    // A stated value that the host would send differently.
    let other = swap(
        SHOP_SAMPLES,
        r#"body = '{"sku":"sku-7","units":2}'"#,
        r#"body = '{"sku":"sku-7","units":"2"}'"#,
    );
    assert!(
        refused("outbound", SHOP, &other)
            .ends_with("Body field units: the sample states \"2\" and the host sends 2."),
    );
    // A request states every declared input, with its declared type.
    for (from, to) in [
        (r#"sku = "sku-7", "#, ""),
        ("units = 2 }", "units = \"2\" }"),
        ("units = 2 }", "units = 2, note = \"x\" }"),
    ] {
        let message = refused("outbound", SHOP, &swap(SHOP_SAMPLES, from, to));
        assert_eq!(
            message,
            "samples/shop.toml · place.accepted · Give request.inputs exactly these values: key: String, sku: String, units: Int. Write a closed set as its text."
        );
    }
}

#[test]
fn a_malformed_sample_is_refused_without_quoting_it() {
    let accepted = one(
        "place",
        "Answered",
        200,
        r#"{"id":"a","status":"accepted","units":2}"#,
    );
    let credential = "synthetic-credential-7f3a";
    for (samples, fragment) in [
        (
            one("cancel", "Unknown", 500, ""),
            "cancel.s · Name a call declared in [outbound.shop.calls].",
        ),
        (
            swap(&accepted, "Answered", "Failed"),
            "Set expect to Answered, Refused or Unknown",
        ),
        (swap(&accepted, "200", "99"), "status from 100 to 599"),
        (
            swap(&accepted, "status", "stauts"),
            "samples/shop.toml · Write each sample as [call.name]",
        ),
        (
            format!("{accepted}headers = {{ set-cookie = \"{credential}\" }}\n"),
            "Never record a credential or a cookie.",
        ),
        (
            format!(
                "{accepted}[place.s.request]\ninputs = {{ key = \"k\", sku = \"s\", units = 1 }}\nheaders = {{ Authorization = \"Bearer {credential}\" }}\n"
            ),
            "Never record a credential or a cookie.",
        ),
        (
            format!("{accepted}token = \"{credential}\"\n"),
            "samples/shop.toml · Write each sample as [call.name]",
        ),
    ] {
        let message = refused("outbound", SHOP, &samples);
        assert!(message.contains(fragment), "{fragment}\n{message}");
        assert!(!message.contains(credential), "{message}");
    }
    // A file that no declared destination owns would never be compared.
    for name in ["store.toml", "shop.json", "shop.toml.bak"] {
        let message = refused_files("outbound", SHOP, &[(name, &accepted)]);
        assert!(
            message.starts_with(&format!("samples/{name} · Name each file")),
            "{message}"
        );
    }
}

/// A delivering pass and a run are the last steps before a request leaves.
/// Both refuse a tree whose samples fail, before they read a credential or
/// reach a database. An operator can still inspect, stage and cancel.
#[test]
fn nothing_is_sent_from_a_tree_whose_samples_fail() {
    let kit = |dir: &Path, args: &[&str]| {
        let out = Command::new(KIT)
            .arg(args[0])
            .arg(dir)
            .args(&args[1..])
            .env_remove("GATEWAY_KEY")
            .env_remove("SHOP_TOKEN")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        String::from_utf8_lossy(&out.stderr)[..4].to_owned()
    };
    let processing =
        r#"{"id":"c","status":"processing","amount":1,"currency":"eur","metadata":{"order":"o"}}"#;
    let failing = one("charge", "Answered", 200, processing);
    let queue = project("payments", GATEWAY, &[("gateway.toml", &failing)]);
    assert_eq!(
        kit(queue.path(), &["dispatch", "--postgres", "pay"]),
        "N104"
    );
    // These never send, so they go on to the database, which is absent here.
    let ticket = "a".repeat(64);
    for mode in [
        &["--status"][..],
        &["--stage-only"],
        &["--cancel", &ticket],
        &["--install", "aiv_sender"],
    ] {
        let args = [&["dispatch", "--postgres", "pay"], mode].concat();
        assert_eq!(kit(queue.path(), &args), "Q502", "{mode:?}");
    }
    // With samples that pass, the pass goes on to ask for its credential.
    let queue = project("payments", GATEWAY, &[("gateway.toml", GATEWAY_SAMPLES)]);
    assert_eq!(
        kit(queue.path(), &["dispatch", "--postgres", "pay"]),
        "N103"
    );

    let wrong = swap(SHOP, "\"status:Status\"", "\"state:Status\"");
    let console = project("outbound", &wrong, &[("shop.toml", SHOP_SAMPLES)]);
    assert_eq!(kit(console.path(), &["run"]), "N104");
    let console = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    assert_eq!(kit(console.path(), &["run"]), "N103");
}
