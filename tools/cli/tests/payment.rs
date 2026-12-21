#![cfg(feature = "server")]
//! Check payment decisions with an independent Aiv oracle. No socket or database.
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
const GATEWAY: &str = include_str!("../../../examples/payments/src/gateway.aivl");
const ORACLE: &str = include_str!("payment/oracle.aivl");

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
        .env("PROVIDER_TOKEN", "synthetic-provider-token")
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
fn judge(payment: &str, gateway: &str) -> String {
    let (head, rest) = MANIFEST.split_once("[encryption]").unwrap();
    let (_, outbound) = rest.split_once("[outbound.provider]").unwrap();
    let manifest = swap(head, "entry = \"payment\"", "entry = \"oracle\"")
        + "[modules.oracle]\nexports = ['main']\ngrants = ['Print']\nimports = ['aiv/console', 'aiv/tx', 'aiv/outbound/provider', 'domain', 'payment', 'gateway']\n[outbound.provider]"
        + outbound;
    let dir = project(
        &manifest,
        &[
            ("domain", DOMAIN),
            ("payment", payment),
            ("gateway", gateway),
            ("oracle", ORACLE),
        ],
    );
    let out = kit(dir.path(), &["run"]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_decision_matches_an_independent_oracle() {
    assert_eq!(judge(PAYMENT, GATEWAY), "checked \n");
}

/// A test that no wrong program can fail proves nothing.
#[test]
fn the_oracle_detects_each_planted_defect() {
    let mutants = [
        // Overwrite a confirmed outcome.
        (
            "payment",
            "old == domain.Confirmed || old == domain.Failed -> False",
            "old == domain.Failed -> False",
            "transition",
        ),
        (
            "payment",
            "&& next == domain.Payment(..old, stage: next.stage, reference: next.reference)",
            "",
            "payload",
        ),
        (
            "payment",
            "next.stage == domain.Confirmed && next.reference == \"\"",
            "next.stage == domain.Review && next.reference == \"x\"",
            "unproven",
        ),
        (
            "payment",
            "p.stage == domain.Pending && p.reference",
            "p.reference",
            "opening",
        ),
        ("payment", "now >= p.expires", "now > p.expires", "deadline"),
        (
            "payment",
            "p.stage == domain.Pending || p.stage == domain.Unknown",
            "p.stage == domain.Unknown",
            "deadline",
        ),
        (
            "payment",
            "status == \"paid\" && reference != \"\"",
            "status != \"failed\"",
            "event_other",
        ),
        // Call a lost reply a failure, or a refused call unknown.
        (
            "gateway",
            "Error(_) -> unknown(p)\n\nfound",
            "Error(_) -> failed(p)\n\nfound",
            "charge",
        ),
        (
            "gateway",
            "Error(provider.Tls) -> failed(p)",
            "Error(provider.Tls) -> unknown(p)",
            "charge",
        ),
        (
            "gateway",
            "p.amount == amount",
            "amount > 0",
            "other_amount",
        ),
        (
            "gateway",
            "status == \"paid\"",
            "status != \"failed\"",
            "processing",
        ),
    ];
    std::thread::scope(|scope| {
        for group in mutants.chunks(4) {
            scope.spawn(move || {
                for (module, from, to, label) in group {
                    let report = if *module == "payment" {
                        judge(&swap(PAYMENT, from, to), GATEWAY)
                    } else {
                        judge(PAYMENT, &swap(GATEWAY, from, to))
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
fn refused(manifest: &str, payment: &str, code: &str) {
    let dir = project(
        manifest,
        &[
            ("domain", DOMAIN),
            ("payment", payment),
            ("gateway", GATEWAY),
        ],
    );
    let out = kit(dir.path(), &["check", "--json"]);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
}

#[test]
fn the_contract_names_checked_operations() {
    let dir = project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("gateway", GATEWAY),
        ],
    );
    let out = kit(dir.path(), &["inspect", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["payment"]["charge"], "gateway.charge");
    assert_eq!(report["effects"]["payment.main"], serde_json::json!([]));
    let build = kit(dir.path(), &["build"]);
    assert!(build.status.success(), "{build:?}");
    let run = kit(dir.path(), &["run"]);
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("aivk pay"),
        "{run:?}"
    );
    // A raw listener would accept a settlement without the provider.
    let bundle = Command::new(KIT)
        .arg("bundle")
        .arg(dir.path())
        .arg("--out")
        .arg(dir.path().join("dist"))
        .output()
        .unwrap();
    assert!(!bundle.status.success());
    let serve = Command::new(KIT)
        .arg("serve")
        .arg(dir.path())
        .args(["--postgres", "pay"])
        .output()
        .unwrap();
    assert!(!serve.status.success());
    assert!(String::from_utf8_lossy(&serve.stderr).starts_with("I004"));

    for (from, to) in [
        // Private, absent, wrongly typed, pure or effectful in the wrong role.
        ("charge = \"gateway.charge\"", "charge = \"gateway.settle\""),
        ("charge = \"gateway.charge\"", "charge = \"gateway.refund\""),
        (
            "charge = \"gateway.charge\"",
            "charge = \"gateway.charged\"",
        ),
        ("review = \"payment.review\"", "review = \"payment.event\""),
        ("event = \"payment.event\"", "event = \"gateway.lookup\""),
        ("key_seconds = 86400", "key_seconds = 0"),
        ("edition = 4", "edition = 4\n[access]\nmember = ['stage']\n"),
    ] {
        // Tables cannot precede top-level keys. Move the access table to the end.
        let manifest = if to.contains("[access]") {
            format!("{MANIFEST}\n[access]\nmember = ['stage']\n")
        } else {
            swap(MANIFEST, from, to)
        };
        let code = if to.contains("[access]") {
            "P420"
        } else {
            "N201"
        };
        refused(&manifest, PAYMENT, code);
    }
    for env in ["AIV_PAYMENTS_KEY", "AIV_DATABASE_URL", "PATH"] {
        refused(
            &swap(MANIFEST, "PROVIDER_WEBHOOK_SECRET", env),
            PAYMENT,
            "N101",
        );
    }
    // The voter itself stays pure.
    let effectful = swap(PAYMENT, "main key next", "main!Http<provider> key next");
    let dir = project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", &effectful),
            ("gateway", GATEWAY),
        ],
    );
    assert!(!kit(dir.path(), &["check"]).status.success());
}
