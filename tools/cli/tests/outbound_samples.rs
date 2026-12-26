//! Compare an outbound contract with recorded provider replies. No socket is
//! opened. The verdict comes from the generated host module, so OTP is needed.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

mod projects;
use projects::KIT;

const SHOP_SAMPLES: &str = include_str!("../../../examples/outbound/samples/shop.toml");
const GATEWAY_SAMPLES: &str = include_str!("../../../examples/payments/samples/gateway.toml");

/// How the contract of a test differs from the one of its example: a text of its
/// types, and values of its form.
struct Contract<'a> {
    example: &'a str,
    types: &'a [(&'a str, &'a str)],
    form: &'a [&'a str],
}

impl Contract<'_> {
    fn service(&self) -> &'static str {
        match self.example {
            "outbound" => "shop",
            _ => "gateway",
        }
    }
}

const SHOP: Contract = Contract {
    example: "outbound",
    types: &[],
    form: &[],
};
const GATEWAY: Contract = Contract {
    example: "payments",
    ..SHOP
};
/// The declaration reads a field that the provider does not send.
const STATE: Contract = Contract {
    types: &[("status Status", "state Status")],
    ..SHOP
};

fn project(contract: &Contract, samples: &[(&str, &str)]) -> TempDir {
    let dir = projects::example(contract.example);
    let service = contract.service();
    let types = format!("contracts/outbound/{service}.aivl");
    for (from, to) in contract.types {
        projects::edit(dir.path(), &types, from, to);
    }
    let form = format!("outbound/{service}");
    projects::fill(dir.path(), &form, contract.form);
    fs::create_dir(dir.path().join("samples")).unwrap();
    for (file, text) in samples {
        fs::write(dir.path().join("samples").join(file), text).unwrap();
    }
    dir
}

#[track_caller]
fn passes(contract: &Contract, samples: &str) -> Value {
    let file = format!("{}.toml", contract.service());
    let dir = project(contract, &[(&file, samples)]);
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[track_caller]
fn refused_files(contract: &Contract, samples: &[(&str, &str)]) -> String {
    let dir = project(contract, samples);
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
fn refused(contract: &Contract, samples: &str) -> String {
    let file = format!("{}.toml", contract.service());
    refused_files(contract, &[(&file, samples)])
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
    let message = refused(&STATE, SHOP_SAMPLES);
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
    let dir = project(&STATE, &[("shop.toml", SHOP_SAMPLES)]);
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
    assert_eq!(passes(&SHOP, SHOP_SAMPLES)["samples"], 5);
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
    let report = passes(&GATEWAY, GATEWAY_SAMPLES);
    assert_eq!(report["samples"], 7);
    // An expected Unknown passes for any cause, so the report shows which.
    assert_eq!(
        passes(&SHOP, SHOP_SAMPLES)["unknown_samples"],
        json!({
            "samples/shop.toml · place.backordered": "Unknown(Unexpected)",
            "samples/shop.toml · place.unavailable": "Unknown(Status(503))"
        })
    );
}

/// HTTP gives a 204 no body, so the reply could never be an answer.
#[test]
fn a_status_without_a_body_is_no_answer() {
    let dir = project(&SHOP, &[]);
    for statuses in ["204", "200, 205"] {
        let out = Command::new(KIT)
            .args(["form", "outbound/shop"])
            .arg(format!("place.accept={statuses}"))
            .arg("--project")
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{out:?}");
        let said = [out.stdout, out.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(
            said.contains("place.accept · HTTP gives 204 and 205 no body"),
            "{said}"
        );
    }
}

/// A project without samples needs no OTP for it, and the report names the
/// calls that no recording covers.
#[test]
fn a_project_without_samples_reports_none() {
    let dir = project(&SHOP, &[]);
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

/// The seal lists each reply, so a check compares what is there. It names an answer
/// that lost its last reply.
#[test]
fn an_answer_without_a_reply_is_named() {
    let fewer = SHOP_SAMPLES.split("[find.shipped]").next().unwrap();
    let report = passes(&SHOP, fewer);
    assert_eq!(report["samples"], 4);
    assert_eq!(report["answers_without_samples"], json!(["shop.find 200"]));
    // So is a declared refusal that no reply shows. Its type was never read.
    let duplicate = "[place.duplicate]\norigin = \"written\"\nexpect = \"Refused\"\nstatus = 409\nbody = '{\"code\":\"duplicate\"}'\n";
    let report = passes(&SHOP, &swap(SHOP_SAMPLES, duplicate, ""));
    assert_eq!(report["samples"], 4);
    assert_eq!(report["answers_without_samples"], json!(["shop.place 409"]));
}

/// A file that holds no evidence is refused, and so is one in the place of the folder.
#[test]
fn a_sample_file_holds_at_least_one_reply() {
    let commented: String = SHOP_SAMPLES.lines().map(|l| format!("# {l}\n")).collect();
    for (text, fragment) in [
        ("", "samples/shop.toml · Record at least one reply."),
        (&commented, "samples/shop.toml · Record at least one reply."),
        (
            "[find]\n",
            "samples/shop.toml · find · Record at least one reply or remove the table.",
        ),
        (
            "[nosuchcall]\n",
            "samples/shop.toml · nosuchcall · Name a call of the form outbound/shop.",
        ),
    ] {
        assert_eq!(refused(&SHOP, text), fragment);
    }
    let dir = project(&SHOP, &[]);
    fs::remove_dir(dir.path().join("samples")).unwrap();
    fs::write(dir.path().join("samples"), "").unwrap();
    let out = Command::new(KIT)
        .arg("check")
        .arg(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("samples"), "{said}");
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

/// Every value that an approval covers is in the listing.
#[test]
fn an_approval_names_every_reply_that_it_covers() {
    let dir = project(&SHOP, &[("shop.toml", SHOP_SAMPLES)]);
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
An operator approves these replies with aivk contract seal shop --key FILE.
"#
    );

    // A shrunken file shows what is left and what is missing.
    let fewer = SHOP_SAMPLES.split("[find.shipped]").next().unwrap();
    fs::write(dir.path().join("samples/shop.toml"), fewer).unwrap();
    let (ok, out, _) = review(dir.path());
    assert!(ok);
    assert!(
        out.starts_with("samples/shop.toml · recorded replies: 4\n"),
        "{out}"
    );
    assert!(out.contains("\n  find 200 · no recorded reply\n"), "{out}");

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
        assert!(!out.contains("An operator approves"), "{out}");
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
        let dir = project(&SHOP, &[("shop.toml", &named(name))]);
        for args in [&["inspect", "--samples"][..], &["check"]] {
            let out = Command::new(KIT)
                .args(args)
                .arg(dir.path())
                .output()
                .unwrap();
            let err = String::from_utf8(out.stderr).unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(
                err.starts_with("N104 · samples/shop.toml · ")
                    && (err.contains("Name a sample with two lowercase identifiers")
                        || err.contains("Name each call and each sample")),
                "{err}"
            );
            // The name is there with each odd character as an escape.
            assert!(
                !err.contains(['\u{1b}', '\u{202e}']) && !err.contains("\n  place."),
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
    let message = refused(&SHOP, &keys);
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
    let message = refused(&SHOP, &text);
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
    let dir = project(&SHOP, &[("shop.toml", &hostile)]);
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
                    let dir = project(&SHOP, &[("shop.toml", samples)]);
                    judge(name, dir.path());
                }
            });
        }
    });
    // A file name is text from the project too.
    let name = "x\n  forged.row\u{1b}[2A.toml";
    let dir = project(&SHOP, &[("shop.toml", SHOP_SAMPLES)]);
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
            &SHOP,
            &[("shop.toml", &one("place", "Answered", 200, &body))],
        );
        let (ok, out, err) = review(dir.path());
        assert!(ok, "{err}");
        assert!(out.lines().all(|line| line.chars().count() <= 78), "{out}");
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
    let dir = project(&SHOP, &[("shop.toml", &built)]);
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
        let dir = project(&SHOP, &[("shop.toml", samples)]);
        let (ok, out, _) = review(dir.path());
        ok.then_some(out)
    };
    let original = read(SHOP_SAMPLES).unwrap();
    // Change each word and each number that is not in a comment, one at a time.
    // `aivk check` refuses an origin that the Kit did not write, so none is here.
    let mut changed = Vec::new();
    let mut start = 0;
    for line in SHOP_SAMPLES.split_inclusive('\n') {
        if !line.starts_with('#') && !line.starts_with("origin") {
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
        &STATE,
        &[(
            "shop.toml",
            &SHOP_SAMPLES.replace("\"status\"", "\"state\""),
        )],
    );
    let (ok, out, _) = review(dir.path());
    assert!(ok && out.contains("    state = \"shipped\"\n"), "{out}");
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
        let message = refused(&SHOP, &found("Answered", &headers));
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
    for headers in [
        "Content-Length = \"39\"",
        "transfer-encoding = \"Chunked\"",
        &many(63),
    ] {
        assert_eq!(passes(&SHOP, &found("Answered", headers))["samples"], 1);
    }
    // An interim response is not an answer, whatever follows it here.
    let interim = swap(&found("Unknown", ""), "200", "100");
    assert_eq!(passes(&SHOP, &interim)["samples"], 1);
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
        let message = refused(&SHOP, &found("Answered", headers));
        assert!(message.contains(fragment), "{fragment}\n{message}");
    }
}

/// An expected Unknown is a decision too. When a later declaration starts to
/// understand that reply, the sample says so.
#[test]
fn an_expected_unknown_fails_once_the_declaration_admits_the_reply() {
    let admitted = Contract {
        types: &[("Accepted | Shipped", "Accepted | Shipped | Backordered")],
        ..SHOP
    };
    let message = refused(&admitted, SHOP_SAMPLES);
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
        let message = refused(&SHOP, &one(call, expect, status, body));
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
        let message = refused(&GATEWAY, &one(call, expect, status, &body));
        let first = message.lines().next().unwrap();
        assert!(first.ends_with(fragment), "{fragment}\n{message}");
    }
}

/// The contract also says where each input goes. Each change below still
/// compiles, and only a stated request can show that the provider expects
/// something else.
#[test]
fn a_stated_request_is_compared_with_the_one_the_host_builds() {
    for (example, value, issue) in [
        (
            &SHOP,
            "PlaceInput.sku=item",
            "samples/shop.toml · place.accepted · request · Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            &SHOP,
            "PlaceInput.key=header idem-key",
            "samples/shop.toml · place.accepted · request · Header \"idempotency-key\": the sample states it and the host sends nothing there.",
        ),
        (
            &SHOP,
            "place.path=/v2/orders",
            "samples/shop.toml · place.accepted · request · Path: the sample and the host differ.",
        ),
        (
            &SHOP,
            "find.path=/v1/orders?key={key}",
            "samples/shop.toml · find.shipped · request · Path: the sample and the host differ.",
        ),
        (
            &GATEWAY,
            "fixed=gateway-version \"2027-01-01\"",
            "samples/gateway.toml · charge.succeeded · request · Header \"gateway-version\": the sample and the host differ.",
        ),
        (
            &GATEWAY,
            "ChargeInput.order=order",
            "samples/gateway.toml · charge.succeeded · request · Body field \"metadata.order\": the sample states it and the host sends nothing there.",
        ),
        (
            &GATEWAY,
            "body=json",
            "samples/gateway.toml · charge.succeeded · request · The stated body is not in the declared encoding, json.",
        ),
    ] {
        let samples = match example.example {
            "outbound" => SHOP_SAMPLES,
            _ => GATEWAY_SAMPLES,
        };
        let changed = Contract {
            form: &[value],
            ..*example
        };
        assert_eq!(refused(&changed, samples), issue);
    }
    // A stated value that the host would send differently.
    let other = swap(
        SHOP_SAMPLES,
        r#"body = '{"sku":"sku-7","units":2}'"#,
        r#"body = '{"sku":"sku-7","units":"2"}'"#,
    );
    assert!(
        refused(&SHOP, &other).ends_with("Body field \"units\": the sample and the host differ."),
    );
    // A stated body is the whole body, compared key by key.
    let documented = r#"body = '{"sku":"sku-7","units":2}'"#;
    let nested = Contract {
        form: &["PlaceInput.sku=item.sku"],
        ..SHOP
    };
    let moved = Contract {
        form: &["PlaceInput.sku=item"],
        ..SHOP
    };
    for (contract, body, fragment) in [
        (
            &nested,
            r#"body = '{"item.sku":"sku-7","units":2}'"#,
            "Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            &moved,
            r#"body = '{"sku":null,"units":2}'"#,
            "Body field \"item\": the host sends it and the sample states nothing there.",
        ),
        (
            &SHOP,
            r#"body = '{"sku":"sku-7","units":2,"note":null}'"#,
            "Body field \"note\": the sample states it and the host sends nothing there.",
        ),
        (
            &SHOP,
            r#"body = '{"sku":"sku-7"}'"#,
            "Body field \"units\": the host sends it and the sample states nothing there.",
        ),
        (
            &SHOP,
            r#"body = '{"sku":"sku-8","sku":"sku-7","units":2}'"#,
            "The stated body is not in the declared encoding, json.",
        ),
        (
            &SHOP,
            "body = ''",
            "Body: the host sends it and the sample states nothing there.",
        ),
    ] {
        let message = refused(contract, &swap(SHOP_SAMPLES, documented, body));
        assert!(message.ends_with(fragment), "{fragment}\n{message}");
    }
    let nothing = swap(
        SHOP_SAMPLES,
        "method = \"GET\"\npath = \"/v1/orders/k-1001\"\n",
        "",
    );
    assert!(refused(&SHOP, &nothing).starts_with(
        "samples/shop.toml · find.shipped · A request with inputs alone compares nothing."
    ),);
    let sent = swap(
        SHOP_SAMPLES,
        "path = \"/v1/orders/k-1001\"\n",
        "path = \"/v1/orders/k-1001\"\nbody = '{}'\n",
    );
    assert!(
        refused(&SHOP, &sent)
            .ends_with("Body: the sample states it and the host sends nothing there."),
    );
    // A request states every declared input, with its declared type.
    for (from, to) in [
        (r#"sku = "sku-7", "#, ""),
        ("units = 2 }", "units = \"2\" }"),
        ("units = 2 }", "units = 2, note = \"x\" }"),
    ] {
        let message = refused(&SHOP, &swap(SHOP_SAMPLES, from, to));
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
            "cancel · Name a call of the form outbound/shop.",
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
        let message = refused(&SHOP, &samples);
        assert!(message.contains(fragment), "{fragment}\n{message}");
        assert!(!message.contains(credential), "{message}");
    }
    // A directory holds nothing that could be compared.
    let dir = project(&SHOP, &[("shop.toml", &accepted)]);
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
        let message = refused_files(&SHOP, &[(name, &accepted)]);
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
    let queue = project(&GATEWAY, &[("gateway.toml", &failing)]);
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
    let queue = project(&GATEWAY, &[("gateway.toml", GATEWAY_SAMPLES)]);
    assert_eq!(
        kit(queue.path(), &["dispatch", "--postgres", "pay"]),
        "Q502"
    );

    let console = project(&STATE, &[("shop.toml", SHOP_SAMPLES)]);
    assert_eq!(kit(console.path(), &["run"]), "N104");
    let console = project(&SHOP, &[("shop.toml", SHOP_SAMPLES)]);
    // This program starts. It has no double to reach.
    let out = Command::new(KIT).arg("run").arg(console.path()).output();
    let out = String::from_utf8(out.unwrap().stdout).unwrap();
    assert_eq!(out, "not sent, then not sent\n");
}

/// Replies of the shop with the largest body that a destination can allow. The call
/// `rows` answers with the type `Rows`, and `places` says where its fields are.
fn large(rows: &str, places: &[&str], replies: &[(&str, &str, String)]) -> TempDir {
    let form = [
        &[
            "max_bytes=1048576",
            "rows.method=GET",
            "rows.path=/v1/rows",
            "rows.inputs=none",
            "rows.reply=Rows",
            "rows.accept=200",
            "rows.refuse=none",
        ],
        places,
    ]
    .concat();
    let types = format!("{rows}\nProblem(");
    let contract = Contract {
        types: &[("Problem(", &types)],
        form: &form,
        ..SHOP
    };
    let mut samples = String::new();
    for call in ["find", "rows"] {
        for (i, (_, expect, body)) in replies.iter().enumerate().filter(|(_, r)| r.0 == call) {
            samples += &format!(
                "[{call}.r{i:02}]\nexpect = \"{expect}\"\nstatus = 200\nbody = '{body}'\n\n"
            );
        }
    }
    project(&contract, &[("shop.toml", &samples)])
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
        // 350,000 declared records, and the host refuses each one.
        (
            "rows",
            long("[]"),
            "\"rows[0]\" is declared an object and the sample has a list",
        ),
    ];
    let rows = "Rows(rows List(Row))\nRow(a Result(Int, Nil))";
    std::thread::scope(|scope| {
        for (call, body, why) in &cases {
            scope.spawn(move || {
                let dir = large(rows, &["Row.a=b.c.d"], &[(call, "Answered", body.clone())]);
                let said = refusal(&["check"], dir.path(), None);
                assert!(said.starts_with("N104 · samples/shop.toml · "), "{said}");
                assert!(said.contains(why), "{why} · {said}");
            });
        }
        // The host accepts as many that are empty.
        scope.spawn(|| {
            let dir = large(rows, &["Row.a=b.c.d"], &[("rows", "Answered", long("{}"))]);
            let out = Command::new(KIT)
                .arg("check")
                .arg(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        });
    });
}

/// Whoever reads the replies gets every value of the longest one. One whose places
/// alone are too long to hold is refused by its name, and nothing of it is shown.
#[test]
fn a_listing_is_whole_or_refused() {
    let rows = "Rows(rows List(Int))";
    let list = |replies: &[(&str, &str, String)]| review(large(rows, &[], replies).path());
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
        "Rows(rows List(Int))",
        &[],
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
    let dir = project(&SHOP, &[("shop.toml", SHOP_SAMPLES)]);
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
    let dir = project(&SHOP, &[]);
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
    let dir = project(&SHOP, &[("shop.toml", SHOP_SAMPLES)]);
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
        "Rows(rows List(Int))",
        &[],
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
    let rows = "Rows(rows List(Int))";
    let dir = large(rows, &[], &[("find", "Unknown", "[1,2]".into())]);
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
    let dir = project(&SHOP, &[]);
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
    let rows = "Rows(rows List(Int))";
    let dir = large(rows, &[], &[("find", "Unknown", "[1,2]".into())]);
    let said = refusal(&["inspect", "--samples"], dir.path(), Some(&path));
    assert!(
        said.starts_with("B002 · samples.escript left no complete result."),
        "{said}"
    );
}
