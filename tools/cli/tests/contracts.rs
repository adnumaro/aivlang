//! Contract files. The Kit writes the form of a definition, the author fills
//! it, and the build refuses a hole or any change to the form. No socket is
//! opened. `outbound_tls` runs the live outcomes from the same kind of file.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const PLACE: &str = "contracts/gateway.contract";
const CONTRACT: &str = include_str!("../../../examples/gateway/contracts/gateway.contract");
const MANIFEST: &str = include_str!("../../../examples/gateway/aiv.toml");
const FILES: [(&str, &str); 4] = [
    (
        "src/payment.aivl",
        include_str!("../../../examples/gateway/src/payment.aivl"),
    ),
    (
        "src/domain.aivl",
        include_str!("../../../examples/gateway/src/domain.aivl"),
    ),
    (
        "src/adapter.aivl",
        include_str!("../../../examples/gateway/src/adapter.aivl"),
    ),
    (
        "samples/gateway.toml",
        include_str!("../../../examples/gateway/samples/gateway.toml"),
    ),
];

fn project(manifest: &str, contract: &str) -> TempDir {
    let dir = tempdir().unwrap();
    for name in ["src", "samples", "contracts"] {
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    for (file, text) in FILES {
        fs::write(dir.path().join(file), text).unwrap();
    }
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::write(dir.path().join(PLACE), contract).unwrap();
    dir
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

/// A refusal names the file, the line and the field, in its text and as data.
#[track_caller]
fn refused(from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
    let changed = CONTRACT.replacen(from, to, 1);
    assert_ne!(changed, CONTRACT, "{from}");
    let issue = issue(project(MANIFEST, &changed).path(), code);
    let message = issue["message"].as_str().unwrap();
    let start = format!("{PLACE} · line {line} · {field} · ");
    assert!(message.starts_with(&start), "{message}");
    assert_eq!(
        issue["details"],
        serde_json::json!({"file":PLACE,"line":line,"field":field})
    );
    message.into()
}

#[test]
fn the_kit_writes_a_form_that_does_not_build_until_it_is_filled() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("shop");
    assert!(kit(&["new"], &root).status.success());
    let create = |kind: &str, name: &str| {
        Command::new(KIT)
            .args(["contract", kind, name])
            .arg(&root)
            .args(["--call", "charge", "--call", "search"])
            .output()
            .unwrap()
    };
    let out = create("outbound", "gateway");
    assert!(out.status.success(), "{out:?}");
    let form = fs::read_to_string(root.join(PLACE)).unwrap();
    // Every field of the filled example is there, with the same text before its value.
    let fixed = |text: &str| -> Vec<String> {
        text.lines()
            .map(|line| line.rsplit_once(" = ").map_or(line, |(fixed, _)| fixed))
            .filter(|line| !line.starts_with("  ") || line.starts_with("    "))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(fixed(&form), fixed(CONTRACT));
    assert_eq!(form.lines().filter(|line| line.ends_with('?')).count(), 10);
    for optional in ["secret_env", "fixed", "keep", "error", "headers", "refuse"] {
        assert!(
            form.lines()
                .any(|line| line.trim_start().starts_with(optional) && line.ends_with(" = none")),
            "{optional}"
        );
    }
    let message = said(&root, "U001");
    assert!(
        message.starts_with(&format!("{PLACE} · line 3 · host · ")),
        "{message}"
    );
    assert!(message.contains("lowercase.dns.name"), "{message}");
    // The Kit never replaces what an author filled, and knows one kind.
    let again = create("outbound", "gateway");
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).starts_with("IO02"));
    assert_eq!(fs::read_to_string(root.join(PLACE)).unwrap(), form);
    let other = create("inbound", "hooks");
    assert!(String::from_utf8_lossy(&other.stderr).starts_with("U000"));
    assert!(!root.join("contracts/hooks.contract").exists());
    // A second destination gets its form while the first still has holes.
    assert!(create("outbound", "refunds").status.success());
}

#[test]
fn a_filled_contract_reports_what_the_manifest_reported() {
    let dir = project(MANIFEST, CONTRACT);
    let out = kit(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("7 outbound samples"));
    // Edition 4 wrote the same destination in aiv.toml. Nothing else differs.
    let old = kit(&["inspect", "--json"], Path::new("../../examples/payments"));
    let new = kit(&["inspect", "--json"], dir.path());
    assert!(old.status.success() && new.status.success(), "{new:?}");
    assert_eq!(
        String::from_utf8_lossy(&old.stdout),
        String::from_utf8_lossy(&new.stdout)
    );
    let report: Value = serde_json::from_slice(&new.stdout).unwrap();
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
fn each_change_to_the_form_names_its_field_and_line() {
    // A hole.
    let hole = refused("= 3000", "= ?", "U001", 5, "timeout_ms");
    assert!(hole.contains("Replace ? with 1..60000"), "{hole}");
    refused(
        "  type Status { Succeeded Failed }",
        "  ?",
        "U001",
        14,
        "types",
    );
    refused(
        "search(delivery: String) -> Page",
        "search(?) -> ?",
        "U001",
        25,
        "search",
    );
    // A renamed field.
    let renamed = refused("host:", "hostname:", "U002", 3, "hostname");
    assert!(
        renamed.contains("The field on this line is host"),
        "{renamed}"
    );
    refused("    refuse:", "    reject:", "U002", 24, "reject");
    // An extra field.
    let extra = refused("port:", "retries: 0..5 = 3\nport:", "U002", 4, "retries");
    assert!(extra.contains("Remove this line"), "{extra}");
    // A missing field, where it belongs.
    let missing = refused(
        "max_bytes: 1..1048576 = 16384\n",
        "",
        "U002",
        6,
        "max_bytes",
    );
    assert!(
        missing.contains("Insert this line: max_bytes: 1..1048576 = VALUE"),
        "{missing}"
    );
    // A value outside what the field accepts, without repeating the value.
    let value = refused(
        "= GATEWAY_KEY",
        "= synthetic credential",
        "U003",
        7,
        "secret_env",
    );
    assert!(!value.contains("synthetic"), "{value}");
}

#[test]
fn a_destination_has_one_declaration_and_the_folder_holds_only_contracts() {
    let twice = format!(
        "{MANIFEST}\n[outbound.gateway]\nhost = 'pay.example.test'\ntimeout_ms = 1\nmax_bytes = 1\n[outbound.gateway.calls]\n"
    );
    let message = said(project(&twice, CONTRACT).path(), "U000");
    assert!(message.contains("[outbound.gateway]"), "{message}");

    let dir = project(MANIFEST, CONTRACT);
    fs::write(dir.path().join("contracts/notes.md"), "notes").unwrap();
    let message = said(dir.path(), "U000");
    assert!(message.contains("contracts/notes.md"), "{message}");

    let headless = CONTRACT.replacen("contract outbound\n", "", 1);
    let message = said(project(MANIFEST, &headless).path(), "U000");
    assert!(
        message.starts_with(&format!("{PLACE} · line 1 · ")),
        "{message}"
    );

    // Without the file the import has no destination, as in Edition 4.
    let dir = project(MANIFEST, CONTRACT);
    fs::remove_file(dir.path().join(PLACE)).unwrap();
    issue(dir.path(), "N102");
}
