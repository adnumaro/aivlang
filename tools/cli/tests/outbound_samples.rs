//! Compare an outbound contract with recorded provider replies. No socket is
//! opened. The verdict comes from the generated host module, so OTP is needed.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SHOP: &str = include_str!("../../../examples/outbound/aiv.toml");
const SHOP_SAMPLES: &str = include_str!("../../../examples/outbound/samples/shop.toml");
const GATEWAY: &str = include_str!("../../../examples/payments/aiv.toml");
const GATEWAY_SAMPLES: &str = include_str!("../../../examples/payments/samples/gateway.toml");

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The line that an operator approves.
fn stated(text: &str) -> String {
    let replies = text
        .lines()
        .filter(|line| line.starts_with("expect = "))
        .count();
    format!(
        "samples = {{ replies = {replies}, sha256 = \"{}\" }}",
        digest(text)
    )
}

fn unstated(manifest: &str) -> String {
    manifest
        .lines()
        .filter(|line| !line.starts_with("samples = "))
        .map(|line| format!("{line}\n"))
        .collect()
}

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
    let mut manifest = unstated(manifest);
    for (file, text) in samples {
        // Every test below approves the file that it writes.
        let name = file.trim_end_matches(".toml");
        manifest = manifest.replacen(
            &format!("[outbound.{name}]\n"),
            &format!("[outbound.{name}]\n{}\n", stated(text)),
            1,
        );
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
    let report = passes("payments", GATEWAY, GATEWAY_SAMPLES);
    assert_eq!(report["samples"], 7);
    // An expected Unknown passes for any cause, so the report shows which.
    assert_eq!(
        passes("outbound", SHOP, SHOP_SAMPLES)["unknown_samples"],
        json!({
            "samples/shop.toml · place.backordered": "Unknown(Unexpected)",
            "samples/shop.toml · place.unavailable": "Unknown(Status(503))"
        })
    );
}

/// A project without samples needs no OTP for it, and the report names the
/// calls that no recording covers.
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
    assert_eq!(report["samples"], 0, "{report}");
    assert_eq!(
        report["answers_without_samples"],
        json!(["shop.find 200", "shop.place 200", "shop.place 409"])
    );
    let out = Command::new(KIT)
        .arg("check")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .ends_with(" · no recorded reply for shop.find 200, shop.place 200, shop.place 409\n"),
        "{out:?}"
    );
}

/// Whoever meets N104 must not clear it by removing or editing the evidence.
/// Each change leaves the manifest alone, as an author without approval does.
#[test]
fn a_sample_cannot_disappear_or_change_without_an_approval() {
    let wrong = swap(SHOP, "\"status:Status\"", "\"state:Status\"");
    let shipped = swap(
        SHOP_SAMPLES,
        r#"{"id":"ord-1001","status":"shipped""#,
        r#"{"id":"ord-1001","state":"shipped""#,
    );
    let commented: String = SHOP_SAMPLES.lines().map(|l| format!("# {l}\n")).collect();
    let fewer = SHOP_SAMPLES.split("[find.shipped]").next().unwrap();
    let expected = swap(SHOP_SAMPLES, "\"Answered\"", "\"Unknown\"");
    let refusal = |dir: &Path| {
        let out = Command::new(KIT).arg("check").arg(dir).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    for text in ["", &commented, fewer, &shipped, &expected] {
        let dir = project("outbound", &wrong, &[("shop.toml", SHOP_SAMPLES)]);
        fs::write(dir.path().join("samples/shop.toml"), text).unwrap();
        let message = refusal(dir.path());
        assert!(
            message.starts_with(
                "N104 · samples/shop.toml · [outbound.shop] does not state this file."
            ),
            "{message}"
        );
        // A refusal never prints what would clear it.
        assert!(!message.contains(&digest(text)), "{message}");
    }
    // The file, its directory, or a file in the place of the directory.
    let dir = project("outbound", &wrong, &[("shop.toml", SHOP_SAMPLES)]);
    let missing = "N104 · samples/shop.toml · [outbound.shop] states recorded replies and this file is missing.";
    fs::remove_file(dir.path().join("samples/shop.toml")).unwrap();
    assert!(refusal(dir.path()).starts_with(missing));
    fs::remove_dir(dir.path().join("samples")).unwrap();
    assert!(refusal(dir.path()).starts_with(missing));
    fs::write(dir.path().join("samples"), "").unwrap();
    let misplaced = "N104 · samples · Keep recorded replies";
    assert!(refusal(dir.path()).starts_with(misplaced));
    // A file that the manifest does not state is no evidence either.
    fs::write(dir.path().join("aiv.toml"), unstated(SHOP)).unwrap();
    assert!(refusal(dir.path()).starts_with(misplaced));
    fs::remove_file(dir.path().join("samples")).unwrap();
    fs::create_dir(dir.path().join("samples")).unwrap();
    fs::write(dir.path().join("samples/shop.toml"), SHOP_SAMPLES).unwrap();
    assert!(refusal(dir.path()).contains("does not state this file"));

    // An approval of a file that holds no evidence is refused as well.
    for (text, fragment) in [
        ("", "samples/shop.toml · Record at least one reply."),
        (&commented, "samples/shop.toml · Record at least one reply."),
        (
            "[find]\n",
            "samples/shop.toml · find · Record at least one reply or remove the table.",
        ),
        (
            "[nosuchcall]\n",
            "samples/shop.toml · nosuchcall · Name a call declared in [outbound.shop.calls].",
        ),
    ] {
        assert_eq!(refused("outbound", SHOP, text), fragment);
    }
    // The stated number is part of the approval, and the refusal hides it too.
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    let manifest = fs::read_to_string(dir.path().join("aiv.toml")).unwrap();
    let other = swap(&manifest, "replies = 5", "replies = 6");
    fs::write(dir.path().join("aiv.toml"), other).unwrap();
    let message = refusal(dir.path());
    assert!(message.contains("does not state this file"), "{message}");
    assert!(!message.contains('5'), "{message}");
    // A call that lost its last sample is named even after an approval.
    let report = passes("outbound", SHOP, fewer);
    assert_eq!(report["samples"], 4);
    assert_eq!(report["answers_without_samples"], json!(["shop.find 200"]));
    // So is a declared refusal that no reply shows. Its type was never read.
    let answered = SHOP_SAMPLES.replace(
        "[place.duplicate]\nexpect = \"Refused\"\nstatus = 409\nbody = '{\"code\":\"duplicate\"}'\n",
        "",
    );
    assert_ne!(answered, SHOP_SAMPLES);
    let report = passes("outbound", SHOP, &answered);
    assert_eq!(report["samples"], 4);
    assert_eq!(report["answers_without_samples"], json!(["shop.place 409"]));
}

fn review(dir: &Path) -> (bool, String, String) {
    let out = Command::new(KIT)
        .args(["inspect", "--samples"])
        .arg(dir)
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

/// Only this command prints the approval, after every value it covers.
#[test]
fn an_approval_names_every_reply_that_it_covers() {
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    let (ok, out, _) = review(dir.path());
    assert!(ok);
    assert_eq!(
        out,
        r#"samples/shop.toml · recorded replies: 5
  find.shipped · Answered
    HTTP 200
    id = "ord-1001"
    status = "shipped"
    units = 2
    request input key = "k-1001"
    request method = "GET"
    request path = "/v1/orders/k-1001"
  place.accepted · Answered
    HTTP 200
    header request-id = "req-1001"
    id = "ord-1001"
    status = "accepted"
    units = 2
    warehouse = "north" · not read
    request input key = "k-1001"
    request input sku = "sku-7"
    request input units = 2
    request header content-type = "application/json"
    request header idempotency-key = "k-1001"
    request method = "POST"
    request path = "/v1/orders"
    request body = "{\"sku\":\"sku-7\",\"units\":2}"
  place.backordered · Unknown(Unexpected) · "status" is declared one of
      … "accepted", "shipped" and the sample has another text.
    HTTP 200
    id = "ord-1002"
    status = "backordered"
    units = 2
  place.duplicate · Refused
    HTTP 409
    code = "duplicate"
  place.unavailable · Unknown(Status(503)) · Status 503 is in neither accept
      … nor refuse.
    HTTP 503
    text body = "upstream unavailable"
aiv.toml states this file.
"#
    );

    // A shrunken file shows what is left, what is missing and what was stated.
    let fewer = SHOP_SAMPLES.split("[find.shipped]").next().unwrap();
    fs::write(dir.path().join("samples/shop.toml"), fewer).unwrap();
    let (ok, out, _) = review(dir.path());
    assert!(ok);
    assert!(
        out.starts_with("samples/shop.toml · recorded replies: 4\n"),
        "{out}"
    );
    assert!(out.contains("\n  find 200 · no recorded reply\n"), "{out}");
    assert!(
        out.ends_with(&format!(
            "aiv.toml states another file, recorded replies: 5\nAn operator who has read every value above states this file in\n[outbound.shop]:\n{}\n",
            stated(fewer)
        )),
        "{out}"
    );
    // The printed line is the one that the check accepts.
    assert_eq!(passes("outbound", SHOP, fewer)["samples"], 4);

    // Nothing to approve, or samples that fail: no line at all.
    let wrong = swap(
        SHOP_SAMPLES,
        "\"status\":\"shipped\"",
        "\"state\":\"shipped\"",
    );
    let commented: String = SHOP_SAMPLES.lines().map(|l| format!("# {l}\n")).collect();
    for text in ["", &commented, &wrong] {
        fs::write(dir.path().join("samples/shop.toml"), text).unwrap();
        let (ok, out, err) = review(dir.path());
        assert!(!ok && err.starts_with("N104"), "{out}{err}");
        assert!(!(out.clone() + &err).contains(&digest(text)), "{out}{err}");
        assert!(
            !out.contains("An operator who") && !out.contains("samples = {"),
            "{out}"
        );
        // The values of a sample that fails can still be read, here only.
        assert_eq!(
            out.contains("    state = \"shipped\"\n"),
            text == wrong,
            "{out}"
        );
        assert!(
            !err.contains("\"shipped\"") && !err.contains("ord-1001"),
            "{err}"
        );
    }
}

/// The file under approval cannot draw the listing that approves it, and no
/// refusal repeats a name or a key that could act on a terminal.
#[test]
fn recorded_text_cannot_draw_a_line_of_the_report() {
    let order = r#"{"id":"a","status":"accepted","units":2}"#;
    let named = |name: &str| {
        format!("[place.{name}]\nexpect = \"Answered\"\nstatus = 200\nbody = '{order}'\n")
    };
    for name in [
        r#""accepted · Answered\n  place.duplicate · Refused\n  place.shipped""#,
        r#""\u001b[2A\u001b[K""#,
        r#""\u202eabc""#,
        r#""two words""#,
        r#""""#,
    ] {
        let dir = project("outbound", SHOP, &[("shop.toml", &named(name))]);
        for args in [&["inspect", "--samples"][..], &["check"]] {
            let out = Command::new(KIT)
                .args(args)
                .arg(dir.path())
                .output()
                .unwrap();
            let err = String::from_utf8(out.stderr).unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(
                err.starts_with("N104 · samples/shop.toml · Name each call and each sample"),
                "{err}"
            );
            assert!(
                !err.contains(['\u{1b}', '\u{202e}']) && !err.contains("duplicate"),
                "{err}"
            );
        }
    }
    // A key or a text of a reply can be an address or a sequence for a terminal.
    let keys = one(
        "find",
        "Answered",
        200,
        r#"{"id":"a","state":"x","ana@example.test":1,"\u001b[31mred":2,"units":2}"#,
    );
    let message = refused("outbound", SHOP, &keys);
    assert!(
        message.ends_with("does not read: \"state\", 2 that a declaration cannot name."),
        "{message}"
    );
    let text = one(
        "find",
        "Answered",
        200,
        r#"{"id":"a","status":"ana@example.test","units":2}"#,
    );
    let message = refused("outbound", SHOP, &text);
    assert!(
        message.ends_with("and the sample has another text."),
        "{message}"
    );
    // The operator does see each value, quoted, on its own line.
    let hostile = one(
        "place",
        "Answered",
        200,
        r#"{"id":"a\"\n  place.other · Refused\u001b[2A\u009b\u202e","status":"accepted","units":2,"a.b":1,"a":{"b":2}}"#,
    );
    let dir = project("outbound", SHOP, &[("shop.toml", &hostile)]);
    let (ok, out, err) = review(dir.path());
    assert!(ok, "{err}");
    assert_eq!(
        out.lines().filter(|line| line.contains("Refused")).count(),
        1,
        "{out}"
    );
    assert!(
        out.contains(r#"    id = "a\"\n  place.other \u00b7 Refused\u001b[2A\u009b\u202e""#),
        "{out}"
    );
    assert!(
        out.contains("    \"a.b\" = 1 · not read\n    a.b = 2 · not read\n")
            || out.contains("    a.b = 2 · not read\n    \"a.b\" = 1 · not read\n"),
        "{out}"
    );
}

/// A line that an operator or an agent could take for one of the Kit's.
const FORGED: &str = "\\n  samples/shop.toml · recorded replies: 9\\n  forged.row · Answered\\n  samples = { replies = 9 }\\u001b[2A";

/// Every string of a report, or the report itself if it is no JSON.
fn texts(output: &str, found: &mut Vec<String>) {
    fn walk(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            Value::Object(items) => {
                for (key, item) in items {
                    found.push(key.clone());
                    walk(item, found);
                }
            }
            _ => {}
        }
    }
    // What the terminal gets, whether or not somebody reads it as JSON.
    found.push(output.to_owned());
    for line in output.lines() {
        if let Ok(report @ Value::Object(_)) = serde_json::from_str(line) {
            walk(&report, found);
        }
    }
}

/// Put a line break and a forged row at every place of a sample file where
/// text can stand. No line of any output may begin with it, in text or in a
/// string of a JSON report, and nothing may reach a terminal as a command.
#[test]
fn no_position_of_a_sample_file_can_begin_a_line() {
    let quoted = FORGED.replace('"', "\\\"");
    // A JSON body inside a TOML literal keeps the escapes for JSON.
    let reply =
        |id: &str, more: &str| format!(r#"{{"id":"{id}","status":"accepted","units":2{more}}}"#);
    let good = reply("a", "");
    let sample = |head: &str, headers: &str, body: &str, request: &str| {
        format!(
            "{head}\nexpect = \"Answered\"\nstatus = 200\nheaders = {{ {headers} }}\nbody = '{body}'\n{request}"
        )
    };
    let place = |headers: &str, body: &str| sample("[place.s]", headers, body, "");
    let request = |inputs: &str, rest: &str| {
        let head = format!("[place.s.request]\ninputs = {{ {inputs} }}\n{rest}\n");
        sample("[place.s]", "", &good, &head)
    };
    let inputs = r#"key = "k", sku = "s", units = 2"#;
    let positions = [
        ("call", sample(&format!("[\"x{quoted}\".s]"), "", &good, "")),
        (
            "sample",
            sample(&format!("[place.\"x{quoted}\"]"), "", &good, ""),
        ),
        (
            "unknown key",
            format!("{}\n[place.s.\"x{quoted}\"]\n", place("", &good)),
        ),
        (
            "expect",
            place("", &good).replace("Answered", &format!("Answered{quoted}")),
        ),
        (
            "status",
            place("", &good).replace("200", &format!("\"200{quoted}\"")),
        ),
        (
            "header name",
            place(&format!("\"x{quoted}\" = \"v\""), &good),
        ),
        (
            "header value",
            place(&format!("x-a = \"v{quoted}\""), &good),
        ),
        (
            "one-line header value",
            place("x-a = \"samples/shop.toml · recorded replies: 9\"", &good),
        ),
        (
            "length",
            place(
                "content-length = \"samples/shop.toml · recorded replies: 9\"",
                &good,
            ),
        ),
        (
            "coding",
            place(
                "transfer-encoding = \"samples/shop.toml · recorded replies: 9\"",
                &good,
            ),
        ),
        (
            "content coding",
            place(&format!("content-encoding = \"x{quoted}\""), &good),
        ),
        (
            "text body",
            place("", &format!("x{FORGED}"))
                .replace("body = '", "body = \"")
                .replace("'\n", "\"\n"),
        ),
        (
            "declared value",
            place("", &reply(&format!("a{FORGED}"), "")),
        ),
        (
            "set value",
            place("", &good.replace("accepted", &format!("accepted{FORGED}"))),
        ),
        (
            "unread value",
            place("", &reply("a", &format!(r#","x":"v{FORGED}""#))),
        ),
        (
            "unread key",
            place("", &reply("a", &format!(r#","x{FORGED}":1"#))),
        ),
        (
            "nested key",
            place(
                "",
                &reply("a", &format!(r#","x":[{{"y":{{"z{FORGED}":[true]}}}}]"#)),
            ),
        ),
        (
            "key beside a missing one",
            place("", &format!(r#"{{"id":"a","x{FORGED}":1,"units":2}}"#)),
        ),
        (
            "input name",
            request(&format!("{inputs}, \"x{quoted}\" = 1"), "method = \"POST\""),
        ),
        (
            "input value",
            request(
                &inputs.replace("\"s\"", &format!("\"s{quoted}\"")),
                "method = \"POST\"",
            ),
        ),
        (
            "path input",
            sample(
                "[find.s]",
                "",
                &good,
                &format!(
                    "[find.s.request]\ninputs = {{ key = \"k{quoted}\" }}\npath = \"/v1/orders/k\"\n"
                ),
            ),
        ),
        (
            "method",
            request(inputs, &format!("method = \"POST{quoted}\"")),
        ),
        (
            "path",
            request(inputs, &format!("path = \"/v1/orders{quoted}\"")),
        ),
        (
            "request header name",
            request(inputs, &format!("headers = {{ \"x{quoted}\" = \"v\" }}")),
        ),
        (
            "request header value",
            request(
                inputs,
                "headers = { idempotency-key = \"samples/shop.toml · recorded replies: 9\" }",
            ),
        ),
        (
            "request text",
            request(inputs, &format!("body = \"x{quoted}\"")),
        ),
        (
            "request key",
            request(
                inputs,
                &format!(r#"body = '{{"a{FORGED}":1,"sku":"s","units":2}}'"#),
            ),
        ),
        (
            "nested request key",
            request(
                inputs,
                &format!(r#"body = '{{"sku":{{"a{FORGED}":1}},"units":2}}'"#),
            ),
        ),
        (
            "request value",
            request(
                inputs,
                &format!(r#"body = '{{"sku":"s{FORGED}","units":2}}'"#),
            ),
        ),
        (
            "syntax",
            format!("[place.s]\nexpect = \"x{quoted}\" samples/shop.toml · recorded replies: 9\n"),
        ),
    ];
    let rows = [
        "samples/shop.toml · recorded replies: 9",
        "forged.row",
        "samples = { replies = 9",
    ];
    let judge = |name: &str, dir: &Path| {
        for args in [
            &["check"][..],
            &["check", "--json"],
            &["inspect", "--samples"],
            &["repair"],
            &["evidence"],
        ] {
            let out = Command::new(KIT)
                .args(args)
                .arg(dir)
                .env("AIV_PRIVATE_TERMS", "none")
                .output()
                .unwrap();
            let mut found = Vec::new();
            for stream in [out.stdout, out.stderr] {
                let text = String::from_utf8(stream).unwrap();
                assert!(
                    !text.chars().any(|c| c.is_control() && c != '\n'),
                    "{name} · {args:?}\n{text:?}"
                );
                texts(&text, &mut found);
            }
            for text in found {
                for line in text.split(['\n', '\r', '\u{85}', '\u{2028}']) {
                    // The marks of a line that goes on are the Kit's.
                    let start = line.trim_start_matches([' ', '…', '|']);
                    assert!(
                        !rows.iter().any(|row| start.starts_with(row)),
                        "{name} · {args:?} · {line}"
                    );
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for part in positions.chunks(positions.len().div_ceil(6)) {
            let judge = &judge;
            scope.spawn(move || {
                for (name, samples) in part {
                    let dir = project("outbound", SHOP, &[("shop.toml", samples)]);
                    judge(name, dir.path());
                }
            });
        }
    });
    // A file name is text from the project too.
    let name = "x\n  forged.row\u{1b}[2A.toml";
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    if fs::write(dir.path().join("samples").join(name), "").is_ok() {
        judge("file name", dir.path());
        let (_, _, err) = review(dir.path());
        assert!(
            err.contains(r#"samples/"x\n  forged.row\u001b[2A.toml""#),
            "{err}"
        );
    }
}

/// Texts that look alike, numbers that a decoder makes alike and blanks that
/// reach the next line of a terminal are told apart in the listing.
#[test]
fn a_listing_shows_what_a_person_would_not_see() {
    let read = |id: &str, more: &str| {
        let body = format!(r#"{{"id":"{id}","status":"accepted","units":2{more}}}"#);
        let dir = project(
            "outbound",
            SHOP,
            &[("shop.toml", &one("place", "Answered", 200, &body))],
        );
        let (ok, out, err) = review(dir.path());
        assert!(ok, "{err}");
        assert!(
            out.lines()
                .all(|line| line.starts_with("samples = ") || line.chars().count() <= 78),
            "{out}"
        );
        out
    };
    for c in [
        '\u{3164}', '\u{fe0f}', '\u{34f}', '\u{180e}', '\u{115f}', '\u{a0}', '\u{43e}', '\u{e9}',
    ] {
        let out = read(&format!("ord{c}"), "");
        assert!(
            out.contains(&format!("    id = \"ord\\u{:04x}\"\n", c as u32)),
            "{out}"
        );
    }
    let numbers: Vec<_> = [
        "1",
        "1.0",
        "1.00",
        "1.00000000000000000001",
        "1e2",
        "12345678901234567890123",
    ]
    .map(|n| read("a", &format!(r#","x":{n}"#)))
    .into();
    assert_eq!(
        numbers
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        6
    );
    assert!(
        numbers[3].contains("    x = 1.00000000000000000001 · not read\n"),
        "{}",
        numbers[3]
    );
    let blanks = " ".repeat(150);
    let out = read(&format!("a{blanks}samples = {{ replies = 9 }}"), "");
    assert!(
        out.contains(r#"    id = "a\{150 spaces}samples = { replies = 9 }""#),
        "{out}"
    );
    assert!(read(&format!("a{}samples", "x".repeat(150)), "").contains("\"\n      … \"xxx"));
    // What the host builds repeats an input, so it is text of the file as well.
    let built = swap(SHOP_SAMPLES, r#"sku = "sku-7", "#, r#"sku = "\"·", "#);
    let dir = project("outbound", SHOP, &[("shop.toml", &built)]);
    let (_, out, err) = review(dir.path());
    assert!(
        out.contains("· the host sends")
            && out.contains(r#" "{\"sku\":\"\\\"\u00b7\",\"units\":2}""#),
        "{out}{err}"
    );
}

/// Whatever changes in a sample file, the listing changes or the file is
/// refused. A person cannot read a digest, so it does not count.
#[test]
fn two_different_files_never_give_the_same_listing() {
    let read = |samples: &str| {
        let dir = project("outbound", SHOP, &[("shop.toml", samples)]);
        let (ok, out, _) = review(dir.path());
        ok.then(|| {
            out.lines()
                .filter(|line| !line.starts_with("samples = "))
                .collect::<Vec<_>>()
                .join("\n")
        })
    };
    let original = read(SHOP_SAMPLES).unwrap();
    // Change each word and each number that is not in a comment, one at a time.
    let mut changed = Vec::new();
    let mut start = 0;
    for line in SHOP_SAMPLES.split_inclusive('\n') {
        if !line.starts_with('#') {
            let mut word = None;
            for (at, c) in line.char_indices() {
                match (c.is_ascii_alphanumeric(), word) {
                    (true, None) => word = Some(at),
                    (false, Some(from)) => {
                        let last = start + at - 1;
                        let other = if SHOP_SAMPLES.as_bytes()[last] == b'7' {
                            "8"
                        } else {
                            "7"
                        };
                        let mut text = SHOP_SAMPLES.to_owned();
                        text.replace_range(last..=last, other);
                        changed.push((line[from..at].to_owned(), text));
                        word = None;
                    }
                    _ => {}
                }
            }
        }
        start += line.len();
    }
    assert!(changed.len() > 90, "{}", changed.len());
    std::thread::scope(|scope| {
        for part in changed.chunks(changed.len().div_ceil(6)) {
            let (read, original) = (&read, &original);
            scope.spawn(move || {
                for (word, text) in part {
                    assert_ne!(read(text).as_ref(), Some(original), "{word}");
                }
            });
        }
    });
    // The pair of the review: another key in every body and in the declaration.
    let dir = project(
        "outbound",
        &swap(SHOP, "\"status:Status\"", "\"state:Status\""),
        &[(
            "shop.toml",
            &SHOP_SAMPLES.replace("\"status\"", "\"state\""),
        )],
    );
    let (ok, out, _) = review(dir.path());
    assert!(ok && out.contains("    state = \"shipped\"\n"), "{out}");
}

/// A manifest of an earlier Kit gets a refusal that says what changed, and the
/// operator can still reach the step that gives the new line.
#[test]
fn an_earlier_form_of_the_approval_is_explained() {
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    let path = dir.path().join("aiv.toml");
    let manifest = fs::read_to_string(&path).unwrap();
    let digest = digest(SHOP_SAMPLES);
    fs::write(
        &path,
        swap(
            &manifest,
            &stated(SHOP_SAMPLES),
            &format!("samples = \"{digest}\""),
        ),
    )
    .unwrap();
    let out = Command::new(KIT)
        .arg("check")
        .arg(dir.path())
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success());
    assert_eq!(
        err,
        "N104 · samples/shop.toml · [outbound.shop] states this file in the form of an earlier Kit, which held only a digest. The form now also holds the number of replies. An operator reviews the file and gets the new line with aivk inspect --samples.\n"
    );
    let (ok, out, _) = review(dir.path());
    assert!(ok);
    assert!(
        out.ends_with(&format!(
            "aiv.toml states this file in the form of an earlier Kit.\nAn operator who has read every value above states this file in\n[outbound.shop]:\n{}\n",
            stated(SHOP_SAMPLES)
        )),
        "{out}"
    );
}

/// The host reads the framing and the headers of a sample as it reads those
/// of a live reply. The loopback suite compares both on one provider.
#[test]
fn a_sample_is_framed_like_a_live_reply() {
    let order = r#"{"id":"a","status":"shipped","units":2}"#;
    let found = |expect: &str, headers: &str| {
        format!(
            "[find.s]\nexpect = \"{expect}\"\nstatus = 200\nheaders = {{ {headers} }}\nbody = '{order}'\n"
        )
    };
    let many = |count: usize| {
        let lines: Vec<_> = (0..count).map(|n| format!("x-{n} = \"v\"")).collect();
        lines.join(", ")
    };
    for (headers, fragment) in [
        (
            "content-length = \"2000000\"".into(),
            "Unknown(TooLarge). content-length states more than max_bytes, which is 4096.",
        ),
        (
            "content-length = \"400\"".into(),
            "Unknown(Interrupted). content-length does not match the body, which has 39 bytes.",
        ),
        (
            "content-length = \"20\"".into(),
            "Unknown(Unexpected). content-length does not match the body, which has 39 bytes.",
        ),
        (
            "content-length = \"39\", transfer-encoding = \"chunked\"".into(),
            "Unknown(Unexpected). The reply states both transfer-encoding and content-length. The host accepts one of them.",
        ),
        (
            "transfer-encoding = \"gzip\"".into(),
            "Unknown(Unexpected). The host reads the transfer-encoding chunked and no other.",
        ),
        (
            many(64),
            "Unknown(Unexpected). The host refuses the status line or the headers. The sample has 64 header lines.",
        ),
    ] {
        let message = refused("outbound", SHOP, &found("Answered", &headers));
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
    for headers in [
        "Content-Length = \"39\"",
        "transfer-encoding = \"Chunked\"",
        &many(63),
    ] {
        assert_eq!(
            passes("outbound", SHOP, &found("Answered", headers))["samples"],
            1
        );
    }
    // An interim response is not an answer, whatever follows it here.
    let interim = swap(&found("Unknown", ""), "200", "100");
    assert_eq!(passes("outbound", SHOP, &interim)["samples"], 1);
    // What a recording shows must be what the host reads.
    for (headers, fragment) in [
        (
            "content-length = \"39\", Content-Length = \"2\"",
            "State each header once.",
        ),
        (
            "x-a = \"v\\r\\ncontent-length: 2\"",
            "one name and one line of text.",
        ),
        (
            "\"x-a: v\\r\\nx-b\" = \"v\"",
            "one name and one line of text.",
        ),
        (
            "content-encoding = \"gzip\"",
            "The host reads no compressed reply.",
        ),
    ] {
        let message = refused("outbound", SHOP, &found("Answered", headers));
        assert!(message.contains(fragment), "{fragment}\n{message}");
    }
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
            "\"status\" is declared one of \"accepted\", \"shipped\" and the sample has another text.",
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
            "\"data[1].status\" is declared one of \"succeeded\", \"failed\" and the sample has another text.",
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
        let first = message.lines().next().unwrap();
        assert!(first.ends_with(fragment), "{fragment}\n{message}");
    }
}

/// An optional field reads as absent when its path is wrong, and an empty list
/// says nothing about its items. Every sample passes, so the claim itself has
/// to be refused. Marking a field with ? must not be a way around N104.
#[test]
fn a_declared_field_that_no_reply_fills_is_refused() {
    let order = r#"{"id":"a","state":"shipped","units":2}"#;
    let find = one("find", "Answered", 200, order);
    let state = |ty: &str| swap(SHOP, "\"status:Status\"", &format!("\"status:{ty}\""));
    assert!(refused("outbound", SHOP, &find).contains("find.s · expected Answered"));
    assert_eq!(
        refused("outbound", &state("Status?"), &find),
        "samples/shop.toml · Order · No recorded reply has a value at \"status\". Keys there that the declaration does not read: \"state\". Correct the path, record a reply that has it or remove the field."
    );
    assert_eq!(
        passes("outbound", &state("Status?@state"), &find)["samples"],
        1
    );

    let wrong =
        |from: &str, to: &str| refused("payments", &swap(GATEWAY, from, to), GATEWAY_SAMPLES);
    assert_eq!(
        wrong("code:String?@error.code", "code:String?@error.kode"),
        "samples/gateway.toml · ApiError · No recorded reply has a value at \"error.kode\". Keys there that the declaration does not read: \"code\". Correct the path, record a reply that has it or remove the field."
    );
    // The outer key is wrong, or null in every reply.
    assert!(
        wrong("code:String?@error.code", "code:String?@problem.code")
            .contains("No recorded reply has a value at \"problem.code\". Correct the path")
    );
    let null = one(
        "charge",
        "Refused",
        402,
        r#"{"error":{"type":"card_error","code":null}}"#,
    );
    assert!(refused("payments", GATEWAY, &null).contains("has a value at \"error.code\". Correct"));

    // An empty list shows where the list is and not what an item holds.
    let none = one("search", "Answered", 200, r#"{"data":[]}"#);
    let message = refused("payments", GATEWAY, &none);
    assert!(
        message.ends_with(
            " · No recorded reply has an item in \"data\". Record a reply that has one or remove the field."
        ),
        "{message}"
    );
    // Another reply that holds the item's type is evidence for it.
    let charge =
        r#"{"id":"c","status":"succeeded","amount":1,"currency":"eur","metadata":{"order":"o"}}"#;
    let both = none + &one("charge", "Answered", 200, charge);
    assert_eq!(passes("payments", GATEWAY, &both)["samples"], 2);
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
            "samples/shop.toml · place.accepted · request · Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            "outbound",
            SHOP,
            "{ idempotency-key = \"key\" }",
            "{ idem-key = \"key\" }",
            "samples/shop.toml · place.accepted · request · Header \"idempotency-key\": the sample states it and the host sends nothing there.",
        ),
        (
            "outbound",
            SHOP,
            "path = \"/v1/orders\"\n",
            "path = \"/v2/orders\"\n",
            "samples/shop.toml · place.accepted · request · Path: the sample and the host differ.",
        ),
        (
            "outbound",
            SHOP,
            "/v1/orders/{key}",
            "/v1/orders?key={key}",
            "samples/shop.toml · find.shipped · request · Path: the sample and the host differ.",
        ),
        (
            "payments",
            GATEWAY,
            "2026-11-01",
            "2027-01-01",
            "samples/gateway.toml · charge.succeeded · request · Header \"gateway-version\": the sample and the host differ.",
        ),
        (
            "payments",
            GATEWAY,
            "order:String@metadata.order\", \"delivery",
            "order:String@order\", \"delivery",
            "samples/gateway.toml · charge.succeeded · request · Body field \"metadata.order\": the sample states it and the host sends nothing there.",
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
            .ends_with("Body field \"units\": the sample and the host differ."),
    );
    // A stated body is the whole body, compared key by key.
    let documented = r#"body = '{"sku":"sku-7","units":2}'"#;
    let nested = swap(SHOP, "\"sku:String\"", "\"sku:String@item.sku\"");
    let moved = swap(SHOP, "\"sku:String\"", "\"sku:String@item\"");
    for (manifest, body, fragment) in [
        (
            nested.as_str(),
            r#"body = '{"item.sku":"sku-7","units":2}'"#,
            "Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            &moved,
            r#"body = '{"sku":null,"units":2}'"#,
            "Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            SHOP,
            r#"body = '{"sku":"sku-7","units":2,"note":null}'"#,
            "Body field \"note\": the sample states it and the host sends nothing there.",
        ),
        (
            SHOP,
            r#"body = '{"sku":"sku-7"}'"#,
            "Body field \"units\": the host sends it and the sample states nothing there.",
        ),
        (
            SHOP,
            r#"body = '{"sku":"sku-8","sku":"sku-7","units":2}'"#,
            "The stated body is not in the declared encoding, json.",
        ),
        (
            SHOP,
            "body = ''",
            "Body: the host sends it and the sample states nothing there.",
        ),
    ] {
        let message = refused("outbound", manifest, &swap(SHOP_SAMPLES, documented, body));
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
    let nothing = swap(
        SHOP_SAMPLES,
        "method = \"GET\"\npath = \"/v1/orders/k-1001\"\n",
        "",
    );
    assert!(refused("outbound", SHOP, &nothing).starts_with(
        "samples/shop.toml · find.shipped · A request with inputs alone compares nothing."
    ),);
    let sent = swap(
        SHOP_SAMPLES,
        "path = \"/v1/orders/k-1001\"\n",
        "path = \"/v1/orders/k-1001\"\nbody = '{}'\n",
    );
    assert!(
        refused("outbound", SHOP, &sent)
            .ends_with("Body: the sample states it and the host sends nothing there."),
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
            "cancel · Name a call declared in [outbound.shop.calls].",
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
    // A directory holds nothing that could be compared.
    let dir = project("outbound", SHOP, &[("shop.toml", &accepted)]);
    fs::create_dir(dir.path().join("samples/old")).unwrap();
    let out = Command::new(KIT)
        .arg("check")
        .arg(dir.path())
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("N104 · samples/old · Name each file"),
        "{err}"
    );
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
    // With samples that pass, this pass goes on to the database too.
    let queue = project("payments", GATEWAY, &[("gateway.toml", GATEWAY_SAMPLES)]);
    assert_eq!(
        kit(queue.path(), &["dispatch", "--postgres", "pay"]),
        "Q502"
    );

    let wrong = swap(SHOP, "\"status:Status\"", "\"state:Status\"");
    let console = project("outbound", &wrong, &[("shop.toml", SHOP_SAMPLES)]);
    assert_eq!(kit(console.path(), &["run"]), "N104");
    let console = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    // This program starts. It has no double to reach.
    let out = Command::new(KIT).arg("run").arg(console.path()).output();
    let out = String::from_utf8(out.unwrap().stdout).unwrap();
    assert_eq!(out, "not sent, then not sent\n");
}

/// Replies of the shop with the largest body that a destination can allow. The call
/// `rows` answers with the type `Rows`.
fn large(rows: &str, replies: &[(&str, &str, String)]) -> TempDir {
    let manifest = SHOP
        .replace("max_bytes = 4096", "max_bytes = 1048576")
        .replace(
            "[outbound.shop.types]\n",
            &format!("[outbound.shop.types]\n{rows}\n"),
        )
        + "\n[outbound.shop.calls.rows]\nmethod = \"GET\"\npath = \"/v1/rows\"\nreply = \"Rows\"\n";
    let mut samples = String::new();
    for call in ["find", "rows"] {
        for (i, (_, expect, body)) in replies.iter().enumerate().filter(|(_, r)| r.0 == call) {
            samples += &format!(
                "[{call}.r{i:02}]\nexpect = \"{expect}\"\nstatus = 200\nbody = '{body}'\n\n"
            );
        }
    }
    project("outbound", &manifest, &[("shop.toml", &samples)])
}

fn nested(open: &str, inner: &str, close: &str, n: usize) -> String {
    format!("{}{inner}{}", open.repeat(n), close.repeat(n))
}

/// What this command refuses. It prints nothing else.
fn refusal(command: &[&str], dir: &Path, path: Option<&str>) -> String {
    let mut kit = Command::new(KIT);
    kit.args(command).arg(dir);
    if let Some(path) = path {
        kit.env("PATH", path);
    }
    let out = kit.output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// A reply can nest as deep as it is long. One of 100,000 lists took 40 GB in the
/// script that compares it. Each reply has 256 MB now, and the largest one of any
/// shape is compared within them.
#[test]
fn a_reply_of_any_shape_is_compared_with_bounded_memory() {
    let long = |item: &str| {
        let count = (1_048_576 - 11) / (item.len() + 1);
        format!("{{\"rows\":[{}]}}", vec![item; count].join(","))
    };
    let cases = [
        (
            "find",
            "[".repeat(200_000),
            "The body is not one JSON value",
        ),
        (
            "find",
            nested("[", "", "]", 500_000),
            "declared an object and the sample has a list",
        ),
        (
            "find",
            nested("[", "1", ",1]", 200_000),
            "declared an object and the sample has a list",
        ),
        (
            "find",
            nested("{\"id\":", "1", "}", 140_000),
            "\"id\" is declared String and the sample has an object",
        ),
        // 350,000 declared records. The host accepts them, or refuses each one.
        (
            "rows",
            long("{}"),
            "Row · No recorded reply has a value at \"b.c.d\".",
        ),
        (
            "rows",
            long("[]"),
            "\"rows[0]\" is declared an object and the sample has a list",
        ),
    ];
    let rows = "Rows = [\"rows:List(Row)\"]\nRow = [\"a:Int?@b.c.d\"]";
    std::thread::scope(|scope| {
        for (call, body, why) in &cases {
            scope.spawn(move || {
                let dir = large(rows, &[(call, "Answered", body.clone())]);
                let said = refusal(&["check"], dir.path(), None);
                assert!(said.starts_with("N104 · samples/shop.toml · "), "{said}");
                assert!(said.contains(why), "{why} · {said}");
            });
        }
    });
}

/// No reply of this file is too large. Together they have 900,000 keys that no field
/// reads, beside a field that no reply has, and the check names such keys. So the
/// refusal is about the file and does not blame one reply.
#[test]
fn what_is_kept_of_all_replies_has_a_limit_too() {
    let reply = |j: usize| {
        let keys: Vec<_> = (0..60_000).map(|i| format!("\"k{j}_{i}\":1")).collect();
        (
            "rows",
            "Answered",
            format!("{{\"b\":1,{}}}", keys.join(",")),
        )
    };
    let rows = "Rows = [\"a:Int?\", \"b:Int\"]";
    let replies: Vec<_> = (0..15).map(reply).collect();
    let said = refusal(&["check"], large(rows, &replies[..1]).path(), None);
    assert!(
        said.contains("No recorded reply has a value at \"a\"."),
        "{said}"
    );
    let said = refusal(&["check"], large(rows, &replies).path(), None);
    let why = "N104 · samples · Reading this takes more than 256 MB of memory. Record fewer or smaller replies.\n";
    assert!(said.starts_with(why), "{said}");
}

/// Whoever reads the replies gets every value of the longest one. One whose places
/// alone are too long to hold is refused by its name, and nothing of it is shown.
#[test]
fn a_listing_is_whole_or_refused() {
    let rows = "Rows = [\"rows:List(Int)\"]";
    let list = |replies: &[(&str, &str, String)]| review(large(rows, replies).path());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let numbers = format!("[{}]", vec!["1"; 524_287].join(","));
            let (ok, listed, said) = list(&[("find", "Unknown", numbers)]);
            assert!(ok && listed.contains("\n    [524286] = 1"), "{said}");
        });
        scope.spawn(|| {
            let numbers = format!("{{\"rows\":[{}]}}", vec!["1"; 524_200].join(","));
            let (ok, listed, said) = list(&[("rows", "Answered", numbers)]);
            assert!(ok && listed.matches(" = 1\n").count() == 524_200, "{said}");
        });
        scope.spawn(|| {
            let (ok, listed, said) = list(&[("find", "Unknown", nested("[", "7", "]", 500_000))]);
            assert!(ok && listed.contains("[0] = 7"), "{said}");
        });
        scope.spawn(|| {
            let steps = nested("[", "1", ",1]", 40_000);
            let (ok, listed, said) = list(&[("find", "Unknown", "7".into()), ("find", "Unknown", steps)]);
            assert!(!ok && listed.is_empty(), "{said}");
            let why = "N104 · samples/shop.toml · find.r01 · Reading this takes more than 256 MB of memory.";
            assert!(said.starts_with(why), "{said}");
        });
    });
}

/// A PATH whose `escript` changes the script that the Kit wrote and then runs it.
/// The Kit has no switch for these limits, and nobody waits two minutes for a test.
#[cfg(unix)]
fn stand_in(dir: &Path, from: &str, to: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    assert!(include_str!("../../../runtime/beam/samples.escript").contains(from));
    let (file, path) = (dir.join("escript"), std::env::var("PATH").unwrap());
    let script = format!(
        "#!/bin/sh\necho $$ > '{0}/pid'\nls -ld . > '{0}/mode'\nsed 's/{from}/{to}/' samples.escript > edited\nmv edited samples.escript\nPATH='{path}' exec escript \"$@\"\n",
        dir.display()
    );
    fs::write(&file, script).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{path}", dir.display())
}

/// Past a limit of the whole file there is a refusal and no script. The replies that
/// were compared before it are no result.
#[cfg(unix)]
#[test]
fn a_file_past_its_limits_is_refused_and_leaves_no_script() {
    let numbers = format!("[{}]", vec!["1"; 200_000].join(","));
    let dir = large(
        "Rows = [\"rows:List(Int)\"]",
        &vec![("find", "Unknown", numbers); 40],
    );
    let list: &[&str] = &["inspect", "--samples"];
    for (command, from, to, why) in [
        (
            &["check"][..],
            "after 120000 ",
            "after 500 ",
            "samples · The comparison of these replies takes more than two minutes.",
        ),
        (
            list,
            "All =< ?MOST div 2",
            "All =< 20000000",
            "samples/shop.toml · find.r02 · With this reply the list of values takes more than",
        ),
    ] {
        let temp = tempdir().unwrap();
        let path = stand_in(temp.path(), from, to);
        let said = refusal(command, dir.path(), Some(&path));
        assert!(said.starts_with(&format!("N104 · {why}")), "{said}");
        assert_eq!(
            said.matches(" · find.").count(),
            usize::from(command == list),
            "{said}"
        );
        let script = fs::read_to_string(temp.path().join("pid")).unwrap();
        let left = Command::new("ps")
            .args(["-p", script.trim()])
            .output()
            .unwrap();
        assert!(!left.status.success(), "{left:?}");
    }
}

/// A fault of the script is reported without the reply that led to it.
#[cfg(unix)]
#[test]
fn a_fault_of_the_script_shows_no_reply() {
    let temp = tempdir().unwrap();
    let path = stand_in(
        temp.path(),
        "Size = byte_size(Body),",
        "Size = byte_size(Body), {none, Body} = {Body, Body},",
    );
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    let said = refusal(&["check"], dir.path(), Some(&path));
    assert!(
        said.starts_with("B002 · ") && said.contains(",sample,3,"),
        "{said}"
    );
    assert!(
        !said.contains("ord-1001") && !said.contains("badmatch"),
        "{said}"
    );
}

/// Nobody writes to this pipe, so a Kit that opens it waits for ever.
#[cfg(unix)]
#[test]
fn a_pipe_is_no_recording() {
    let dir = project("outbound", SHOP, &[]);
    let pipe = dir.path().join("samples/shop.toml");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let said = refusal(&["check"], dir.path(), None);
    assert!(
        said.starts_with("N104 · samples/shop.toml · Expected a regular file."),
        "{said}"
    );
}

/// The copy of the replies can hold other people's data.
#[cfg(unix)]
#[test]
fn nobody_else_can_open_the_copy_of_the_replies() {
    let temp = tempdir().unwrap();
    let path = stand_in(temp.path(), "exit(answered)", "exit(answered)");
    let dir = project("outbound", SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    let kit = Command::new(KIT)
        .arg("check")
        .arg(dir.path())
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(kit.status.success(), "{kit:?}");
    let mode = fs::read_to_string(temp.path().join("mode")).unwrap();
    assert!(mode.starts_with("drwx------"), "{mode}");
}

/// Somebody ends the Kit, or the system does. The script that it started has minutes
/// of work left and nobody to give the answer to, so it writes none.
#[cfg(unix)]
#[test]
fn a_script_ends_with_the_kit_that_started_it() {
    let numbers = format!("[{}]", vec!["1"; 200_000].join(","));
    let dir = large(
        "Rows = [\"rows:List(Int)\"]",
        &vec![("find", "Unknown", numbers); 60],
    );
    killed(dir.path(), None);
}

/// The process that compares writes its result while the folder goes away. This one
/// never stops writing.
#[cfg(unix)]
#[test]
fn a_result_that_is_written_late_does_not_keep_the_folder() {
    let temp = tempdir().unwrap();
    let path = stand_in(
        temp.path(),
        "exit(answered)",
        "(fun F() -> part(\"x\"), F() end)()",
    );
    let rows = "Rows = [\"rows:List(Int)\"]";
    let dir = large(rows, &[("find", "Unknown", "[1,2]".into())]);
    killed(dir.path(), Some(&path));
}

/// Kill the Kit when its script runs, or when there is some result if a script stands
/// in. The script ends, and no folder is left.
#[cfg(unix)]
fn killed(dir: &Path, path: Option<&str>) {
    let temp = tempdir().unwrap();
    let mut kit = Command::new(KIT);
    if let Some(path) = path {
        kit.env("PATH", path);
    }
    let mut kit = kit
        .arg("check")
        .arg(dir)
        .env("TMPDIR", temp.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let below = |parent: u32| {
        let out = Command::new("ps")
            .args(["-axo", "pid=,ppid="])
            .output()
            .unwrap();
        let table = String::from_utf8(out.stdout).unwrap();
        let parent = parent.to_string();
        let mut rows = table.lines().map(|line| line.split_whitespace());
        rows.find_map(|mut row| {
            let pid = row.next()?.to_owned();
            (row.next() == Some(&parent)).then_some(pid)
        })
    };
    let wait = |what: &str, done: &mut dyn FnMut() -> bool| {
        for _ in 0..1_200 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{what}");
    };
    let mut script = None;
    wait("no script started", &mut || {
        script = below(kit.id());
        script.is_some()
    });
    let folders = || fs::read_dir(temp.path()).unwrap().flatten();
    if path.is_some() {
        wait("no result", &mut || {
            folders().any(|folder| {
                fs::metadata(folder.path().join("results.json")).is_ok_and(|file| file.len() > 1000)
            })
        });
    }
    // SIGKILL. No line of the Kit runs after it.
    kit.kill().unwrap();
    kit.wait().unwrap();
    let script = script.unwrap();
    wait("the script goes on", &mut || {
        let out = Command::new("ps").args(["-p", &script]).output().unwrap();
        !out.status.success()
    });
    // The folder held the replies, and nobody else would remove it.
    let left: Vec<_> = folders().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A file is refused by its size. A sparse one has 10 GB and takes no place.
#[cfg(unix)]
#[test]
fn a_file_of_any_size_is_refused_before_it_is_read() {
    let dir = project("outbound", SHOP, &[]);
    let file = fs::File::create(dir.path().join("samples/shop.toml")).unwrap();
    file.set_len(10 << 30).unwrap();
    let mut kit = Command::new(KIT);
    kit.arg("check").arg(dir.path());
    let kit = kit.stderr(std::process::Stdio::piped());
    let (started, mut kit, mut most) = (std::time::Instant::now(), kit.spawn().unwrap(), 0);
    let status = loop {
        if let Some(status) = kit.try_wait().unwrap() {
            break status;
        }
        let id = kit.id().to_string();
        let out = Command::new("ps").args(["-o", "rss=", "-p", &id]).output();
        let kilobytes = String::from_utf8(out.unwrap().stdout).unwrap();
        most = most.max(kilobytes.trim().parse().unwrap_or(0));
        if most > 200_000 || started.elapsed().as_secs() > 10 {
            kit.kill().unwrap();
        }
    };
    let mut said = String::new();
    std::io::Read::read_to_string(&mut kit.stderr.take().unwrap(), &mut said).unwrap();
    assert_eq!(status.code(), Some(1), "{most} KB, {said}");
    let why = "N104 · samples/shop.toml · This file has more than 64 MiB. Record fewer or smaller replies.";
    assert!(said.starts_with(why), "{said}");
}

/// The script says how many values follow a reply. If one of the last reply is left
/// over, an operator would approve a list that lacks it.
#[cfg(unix)]
#[test]
fn a_listing_that_lost_a_value_is_no_listing() {
    let temp = tempdir().unwrap();
    let path = stand_in(temp.path(), "rows => Count}", "rows => max(Count - 1, 0)}");
    let rows = "Rows = [\"rows:List(Int)\"]";
    let dir = large(rows, &[("find", "Unknown", "[1,2]".into())]);
    let said = refusal(&["inspect", "--samples"], dir.path(), Some(&path));
    assert!(
        said.starts_with("B002 · samples.escript left no complete result."),
        "{said}"
    );
}

/// The check keeps the name of a key, and not the reply that has it, however long the
/// name is. These replies have 40 MiB, and the process that waits has 32 here.
#[cfg(unix)]
#[test]
fn a_key_is_kept_without_its_reply() {
    let temp = tempdir().unwrap();
    let path = stand_in(
        temp.path(),
        "-define(MOST, 268435456)",
        "-define(MOST, 33554432)",
    );
    let reply = |j: usize| {
        let body = format!(
            "{{\"b\":1,\"k{j}{}\":\"{}\"}}",
            "y".repeat(100),
            "x".repeat(1_048_000)
        );
        ("rows", "Answered", body)
    };
    let replies: Vec<_> = (0..40).map(reply).collect();
    let dir = large("Rows = [\"a:Int?\", \"b:Int\"]", &replies);
    let said = refusal(&["check"], dir.path(), Some(&path));
    assert!(
        said.contains("No recorded reply has a value at \"a\"."),
        "{said}"
    );
}
