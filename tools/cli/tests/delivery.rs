//! Check a queued adapter with an independent Aiv oracle and its contract with
//! the dispatcher. No socket or database.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = include_str!("../../../examples/payments/aiv.toml");
const DOMAIN: &str = include_str!("../../../examples/payments/src/domain.aivl");
const PAYMENT: &str = include_str!("../../../examples/payments/src/payment.aivl");
const ADAPTER: &str = include_str!("../../../examples/payments/src/adapter.aivl");
const ORACLE: &str = include_str!("delivery/oracle.aivl");

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    dir
}

fn kit(root: &Path, args: &[&str]) -> Output {
    Command::new(KIT)
        .args(args)
        .arg(root)
        .env("GATEWAY_KEY", "synthetic-gateway-key")
        .output()
        .unwrap()
}

#[track_caller]
fn swap(text: &str, from: &str, to: &str) -> String {
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    changed
}

/// The same modules under a console entry that only prints a verdict.
fn judge(payment: &str, adapter: &str) -> String {
    let (head, rest) = MANIFEST.split_once("[encryption]").unwrap();
    let (_, outbound) = rest.split_once("[outbound.gateway]").unwrap();
    let manifest = swap(head, "entry = \"payment\"", "entry = \"oracle\"")
        + "[modules.oracle]\nexports = ['main']\ngrants = ['Print']\nimports = ['aiv/console', 'aiv/tx', 'aiv/outbound/gateway', 'domain', 'payment', 'adapter']\n[outbound.gateway]"
        + outbound;
    let dir = project(
        &manifest,
        &[
            ("domain", DOMAIN),
            ("payment", payment),
            ("adapter", adapter),
            ("oracle", ORACLE),
        ],
    );
    let out = kit(dir.path(), &["run"]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_adapter_matches_an_independent_oracle() {
    assert_eq!(judge(PAYMENT, ADAPTER), "checked \n");
}

/// A test that no wrong program can fail proves nothing.
#[test]
fn the_oracle_detects_each_planted_defect() {
    const UNKNOWN: &str = "outbound.Unknown(_, _) -> domain.Payment(..p, stage: domain.Unknown)";
    let mutants = [
        // The checker accepts an explicit wrong row. Only a test can reject it.
        (
            "adapter",
            UNKNOWN,
            "outbound.Unknown(_, _) -> failed(p,\"assumed\")",
            "doubt",
        ),
        (
            "adapter",
            "outbound.Unsent(_) -> failed(p,\"not_sent\")",
            "outbound.Unsent(_) -> domain.Payment(..p, stage: domain.Unknown)",
            "unsent",
        ),
        (
            "adapter",
            "failed(p,named(code,kind))",
            "failed(p,kind)",
            "refused",
        ),
        (
            "adapter",
            "charge.amount != p.amount",
            "False",
            "other_amount",
        ),
        (
            "adapter",
            "gateway.Page([charge])",
            "gateway.Page([charge, .._])",
            "ambiguous",
        ),
        (
            "adapter",
            "gateway.ChargeInput(key,p.amount,p.currency,p.order,key)",
            "gateway.ChargeInput(key,p.amount,p.currency,key,p.order)",
            "request",
        ),
        (
            "payment",
            "old == domain.Confirmed || old == domain.Failed",
            "old == domain.Failed",
            "transition",
        ),
        (
            "payment",
            " && next == domain.Payment(..old, stage: next.stage, reference: next.reference, reason: next.reason)",
            "",
            "payload",
        ),
        (
            "payment",
            "next.stage == domain.Confirmed && next.reference == \"\"",
            "next.amount == 0",
            "unproven",
        ),
        (
            "payment",
            "p.stage == domain.Pending && empty",
            "empty",
            "opening",
        ),
    ];
    std::thread::scope(|scope| {
        for group in mutants.chunks(4) {
            scope.spawn(move || {
                for (module, from, to, label) in group {
                    let report = if *module == "payment" {
                        judge(&swap(PAYMENT, from, to), ADAPTER)
                    } else {
                        judge(PAYMENT, &swap(ADAPTER, from, to))
                    };
                    assert!(
                        report.split(' ').any(|found| found == *label),
                        "{from} -> {to}: {report}"
                    );
                }
            });
        }
    });
}

#[track_caller]
fn refused(manifest: &str, adapter: &str, code: &str) -> String {
    let dir = project(
        manifest,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", adapter),
        ],
    );
    let out = kit(dir.path(), &["check", "--json"]);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue["message"].as_str().unwrap().into()
}

/// The mistake that started this work: every other row is a failure.
#[test]
fn a_wildcard_cannot_turn_a_lost_reply_into_a_failure() {
    let wildcard = swap(
        ADAPTER,
        "  outbound.Unknown(_, _) -> domain.Payment(..p, stage: domain.Unknown)\n",
        "  _ -> failed(p,\"other\")\n",
    );
    let message = refused(MANIFEST, &wildcard, "T005");
    assert!(message.contains("outbound.Unknown(_, _)"), "{message}");
    // A status that the operator adds later needs its own decision.
    let extended = swap(
        MANIFEST,
        r#"["succeeded", "failed"]"#,
        r#"["succeeded", "failed", "disputed"]"#,
    );
    let message = refused(&extended, ADAPTER, "T001");
    assert!(message.contains("gateway.Disputed"), "{message}");
}

#[test]
fn the_queue_only_accepts_an_approved_call_and_pure_operations() {
    let dir = project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", ADAPTER),
        ],
    );
    let out = kit(dir.path(), &["inspect", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["dispatch"]["send"]["call"], "gateway.charge");
    // No module of this program holds an effect. The operator named the call.
    assert!(
        report["effects"]
            .as_object()
            .unwrap()
            .values()
            .all(|e| e.as_array().unwrap().is_empty()),
        "{report}"
    );
    assert!(kit(dir.path(), &["build"]).status.success());

    for (from, to) in [
        ("on = \"stage=Pending\"", "on = \"stage=Missing\""),
        ("on = \"stage=Pending\"", "on = \"order=Pending\""),
        ("call = \"gateway.charge\"", "call = \"gateway.refund\""),
        ("call = \"gateway.charge\"", "call = \"other.charge\""),
        // A lookup can never change the provider.
        (
            "call = \"gateway.search\", key = \"delivery\", request = \"adapter.search\", settle = \"adapter.found\"",
            "call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\"",
        ),
        (
            "request = \"adapter.charge\"",
            "request = \"adapter.search\"",
        ),
        (
            "request = \"adapter.charge\"",
            "request = \"adapter.settle\"",
        ),
        ("settle = \"adapter.charged\"", "settle = \"adapter.found\""),
        (
            "settle = \"adapter.charged\"",
            "settle = \"adapter.failed\"",
        ),
        // The operator names the input that carries the delivery's own key.
        ("key = \"key\", ", ""),
        ("key = \"key\", ", "key = \"amount\", "),
        ("key = \"key\", ", "key = \"missing\", "),
        ("deadline_seconds = 86400", "deadline_seconds = 0"),
        ("deadline_seconds = 86400\n", ""),
    ] {
        refused(&swap(MANIFEST, from, to), ADAPTER, "N201");
    }
    // A program that ignores the outcome does not have the required type.
    let blind = swap(
        ADAPTER,
        "charged p:domain.Payment result = case result",
        "charged p:domain.Payment _ = failed(p,\"x\")\n\nother p:domain.Payment result = case result",
    );
    refused(MANIFEST, &blind, "N201");
    // The queue and the member directory are separate for now.
    refused(
        &format!("{MANIFEST}\n[access]\nmember = ['stage']\n"),
        ADAPTER,
        "N201",
    );
    // The storage key can never become a provider credential.
    refused(
        &swap(MANIFEST, "\"GATEWAY_KEY\"", "\"AIV_PAYMENTS_KEY\""),
        ADAPTER,
        "N101",
    );
}
