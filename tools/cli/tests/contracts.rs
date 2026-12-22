//! Contract files. The Kit writes a form from its definition and refuses a
//! hole or any change to it. A shape declares the provider's data and the
//! recorded samples judge it. No socket is opened. `outbound_tls` runs the
//! live outcomes from the same kinds of file.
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
const SAMPLES: &str = "samples/gateway.toml";

macro_rules! example {
    ($($file:literal),*) => {
        [$(($file, include_str!(concat!("../../../examples/gateway/", $file)))),*]
    };
}
const FILES: [(&str, &str); 9] = example![
    "aiv.toml",
    "src/payment.aivl",
    "src/domain.aivl",
    "src/adapter.aivl",
    "samples/gateway.toml",
    "contracts/gateway.form",
    "contracts/gateway.charge.form",
    "contracts/gateway.search.form",
    "contracts/gateway.shape"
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

    let message = placed(&root, "U001", FORM, 3, "host");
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
fn each_change_to_a_form_names_its_field_and_line() {
    let hole = refused(FORM, "= 3000", "= ?", "U001", 5, "timeout_ms");
    assert!(hole.contains("Replace ? with 1..60000"), "{hole}");
    refused(CHARGE, "= Charge\n", "= ?\n", "U001", 6, "reply");
    let renamed = refused(FORM, "host:", "hostname:", "U002", 3, "hostname");
    assert!(
        renamed.contains("The field on this line is host"),
        "{renamed}"
    );
    refused(CHARGE, "refuse:", "reject:", "U002", 8, "reject");
    let extra = refused(FORM, "port:", "retries: 3\nport:", "U002", 4, "retries");
    assert!(extra.contains("Remove this line"), "{extra}");
    let line = "max_bytes: 1..1048576 = 16384\n";
    let missing = refused(FORM, line, "", "U002", 6, "max_bytes");
    assert!(
        missing.contains("Insert this line: max_bytes: 1..1048576 = VALUE"),
        "{missing}"
    );
    // A form holds no declaration and a shape holds no value.
    let text = "record Charge\nreply:";
    let declared = refused(CHARGE, "reply:", text, "U002", 6, "record");
    assert!(declared.contains("never a declaration"), "{declared}");
    let text = "host: localhost\nset Status";
    let value = refused(SHAPE, "set Status", text, "U004", 1, "host");
    assert!(value.contains("holds data only"), "{value}");
    // A value outside what the field accepts, without repeating the value.
    let secret = "= synthetic credential";
    let value = refused(FORM, "= GATEWAY_KEY", secret, "U003", 7, "secret_env");
    assert!(!value.contains("synthetic"), "{value}");
}

#[test]
fn a_shape_equals_what_the_samples_show() {
    let changed = |file: &str, from: &str, to: &str| {
        let dir = project();
        edit(dir.path(), file, from, to);
        dir
    };
    // Declared and never shown: a text, a field and an unread key.
    let failed = changed(SAMPLES, "\"status\":\"failed\"", "\"status\":\"succeeded\"");
    let message = placed(failed.path(), "U005", SHAPE, 3, "Status.failed");
    assert!(message.contains("arrives as Unknown"), "{message}");
    let field = "  amount Int\n  reason Result(String, Nil) at failure.code\n";
    let reason = changed(SHAPE, "  amount Int\n", field);
    placed(reason.path(), "U005", SHAPE, 9, "Charge.reason");
    let stale = changed(SHAPE, "object, metadata", "object, livemode, metadata");
    placed(stale.path(), "U005", SHAPE, 11, "Charge.livemode");
    // Shown and never declared, also inside an item of a list.
    let silent = changed(SHAPE, "  object, metadata.delivery unread\n", "");
    let message = placed(silent.path(), "U005", SHAPE, 5, "Charge");
    assert!(
        message.contains("add this line under the record: metadata.delivery, object unread"),
        "{message}"
    );
    let item = changed(
        SAMPLES,
        "{\"data\":[{\"id\":",
        "{\"data\":[{\"refunded\":true,\"id\":",
    );
    let message = placed(item.path(), "U005", SHAPE, 5, "Charge");
    assert!(message.contains("search.one"), "{message}");
    // An input that no recorded request states.
    let unsent = changed(SAMPLES, "amount=1250&currency=eur", "currency=eur");
    placed(unsent.path(), "U005", SHAPE, 22, "ChargeInput.amount");
    // A reply that the product must not understand proves nothing about the shape.
    let unknown = changed(
        SAMPLES,
        "\"status\":\"processing\"",
        "\"status\":\"processing\",\"risk\":\"high\"",
    );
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
