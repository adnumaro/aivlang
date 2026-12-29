//! Offline checks. The live evidence test runs in access_postgres.
mod projects;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const PRIVATE: &str = "private_evidence_canary";
const SPEC: &str = include_str!("../../../examples/review/product.toml");

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &include_str!("projects/hello.toml"));
    fs::write(
        root.join("src/main.aivl"),
        include_str!("../../../examples/hello/src/main.aivl").replace("Hello", PRIVATE),
    )
    .unwrap();
    dir
}

fn read(root: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(KIT)
        .current_dir(root)
        .args(args)
        .env("AIV_PRIVATE_TERMS", "none")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_IDENTITY_FILE")
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    if args[0] == "evidence" {
        assert!(!text.contains(PRIVATE) && !text.contains(root.to_str().unwrap()));
    }
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_same_ticket_identifies_code_without_claiming_unobserved_controls() {
    let dir = project();
    let root = dir.path();
    let ticket = read(root, &["ticket", "main.main"], true);
    let r = read(
        root,
        &[
            "evidence",
            ".",
            "--profile",
            "soc2",
            "--require-base",
            ticket["base"].as_str().unwrap(),
        ],
        true,
    );
    assert_eq!(r["base"], ticket["base"]);
    assert_eq!(r["kit"]["sources_sha256"], env!("AIV_KIT_SOURCES"));
    assert_eq!(r["kit"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(r["started_unix_ms"].is_u64() && r["finished_unix_ms"].is_u64());
    let c = &r["controls"];
    assert_eq!(c["baseline"]["status"], "pass");
    assert_eq!(c["postgres"]["status"], "not_requested");
    assert_eq!(c["storage"]["status"], "not_declared");
    assert!(c.get("external").is_none());
    assert_eq!(c["product"]["status"], "not_declared");
    assert_eq!(r["assurance"]["period_coverage"], "unverified");
    assert_eq!(r["profile"]["areas"]["availability"]["evidence"], json!([]));
    assert_eq!(r["profile"]["areas"].as_object().unwrap().len(), 5);
    assert!(r.get("compliant").is_none());
    let plain = read(root, &["evidence"], true);
    assert!(plain.get("profile").is_none());
    assert_eq!(plain["controls"]["baseline"]["status"], "not_requested");
    assert_eq!(plain["inputs_sha256"], r["inputs_sha256"]);
    let wrong = read(root, &["evidence", "--postgres", PRIVATE], false);
    #[cfg(feature = "server")]
    assert_eq!(wrong["controls"]["postgres"]["code"], "P401");
    #[cfg(not(feature = "server"))]
    assert_eq!(wrong["controls"]["compiler"]["code"], "X107");
    let stale = read(
        root,
        &["evidence", "--require-base", PRIVATE, "--postgres", PRIVATE],
        false,
    );
    assert_eq!(stale["controls"]["baseline"]["code"], "V003");
    assert_eq!(stale["controls"]["postgres"]["status"], "blocked");
}

#[test]
fn omitted_hex_checks_remain_unverified_in_silent_and_retained_evidence() {
    let dir = project();
    let root = dir.path();
    projects::modules(&root, &r#"entry = "main"
[external]
policy = "skip"
[modules.main]
imports = ["aiv/external/decimal", "aiv/external/gleam_string"]
grants = ["External"]
exports = ["main"]
"#);
    fs::write(
        root.join("src/main.aivl"),
        format!("main!External = gleam_string.uppercase(\"{PRIVATE}\")\n"),
    )
    .unwrap();
    let report = read(root, &["evidence", "--profile", "soc2"], false);
    assert_eq!(report["ok"], false);
    assert_eq!(report["controls"]["compiler"]["status"], "pass");
    assert_eq!(
        report["controls"]["external"],
        json!({
            "scope":"hex_release_metadata", "status":"unverified", "policy":"skip", "packages":2,
            "clear":0, "flagged":0, "unknown":0, "skipped":2
        })
    );
    assert!(
        report["profile"]["areas"]["security"]["evidence"]
            .as_array()
            .unwrap()
            .contains(&json!("external"))
    );
    for name in ["decimal", "gleam_stdlib", "gleam_string"] {
        assert!(!report.to_string().contains(name));
    }

    let receipt = read(root, &["evidence", "--out", "record.json"], false);
    let verify = read(
        root,
        &[
            "evidence",
            "--verify",
            "record.json",
            "--sha256",
            receipt["sha256"].as_str().unwrap(),
        ],
        false,
    );
    assert_eq!(verify["integrity"], "match");
    assert_eq!(verify["ok"], false);
}

#[test]
fn entity_projections_count_real_sql_columns_without_exporting_names() {
    let r = read(Path::new("../../examples/entities"), &["evidence"], true);
    let c = &r["controls"]["storage"];
    assert_eq!(c["mode"], "visible");
    assert_eq!(c["plaintext_fields"], 8);
    assert!(!r.to_string().contains("workspace"));
    let review = read(Path::new("../../examples/review"), &["evidence"], true);
    let c = &review["controls"]["storage"];
    assert_eq!(c["mode"], "sealed");
    assert_eq!(c["plaintext_fields"], 1);
    assert_eq!(c["guarded"], true);
    assert!(!review.to_string().contains("AIV_EDITORIAL_KEY"));
}

#[test]
fn collecting_a_report_cannot_add_inputs_to_the_next_build() {
    let dir = project();
    let root = dir.path();
    let original = read(root, &["evidence"], true);
    for path in ["decision.json", "product.toml", "src/extra.aivl", "infra"] {
        assert_eq!(
            read(root, &["evidence", "--out", path], false)["code"],
            "V001"
        );
        assert!(!root.join(path).exists());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("src", root.join("alias")).unwrap();
        assert_eq!(
            read(root, &["evidence", "--out", "alias/extra.aivl"], false)["code"],
            "V001"
        );
    }
    assert_eq!(read(root, &["evidence"], true)["base"], original["base"]);
}

#[test]
fn product_warnings_are_blocking_even_when_the_implementation_is_unchanged() {
    let dir = project();
    let root = dir.path();
    let spec = root.join("product.toml");
    fs::write(&spec, SPEC).unwrap();
    let clean = read(root, &["evidence"], true);
    assert_eq!(clean["controls"]["product"]["status"], "pass");
    fs::write(
        &spec,
        SPEC.replace("encrypted", "plain")
            .replace("Only publish", PRIVATE),
    )
    .unwrap();
    let risk = read(root, &["evidence"], false);
    assert_eq!(risk["controls"]["product"]["findings"], json!(["ID03"]));
    assert_eq!(risk["controls"]["compiler"]["status"], "pass");
    assert_ne!(risk["product_sha256"], clean["product_sha256"]);
    assert_ne!(risk["base"], clean["base"]);
    assert_eq!(risk["inputs_sha256"], clean["inputs_sha256"]);
    fs::write(&spec, PRIVATE).unwrap();
    let invalid = read(root, &["evidence", "--postgres", PRIVATE], false);
    assert_eq!(invalid["controls"]["product"]["code"], "S001");
    assert_eq!(invalid["controls"]["postgres"]["status"], "blocked");
    assert!(invalid["base"].is_null());
    fs::write(&spec, SPEC).unwrap();
    fs::write(root.join("decision.json"), PRIVATE).unwrap();
    let invalid = read(root, &["evidence"], false);
    assert_eq!(invalid["controls"]["decision"]["code"], "D005");
    assert!(invalid["base"].is_null());
}

#[test]
fn reports_are_new_private_files_and_pins_cover_the_exact_bytes() {
    let dir = project();
    let root = dir.path();
    let path = root.join("record.json");
    let save = ["evidence", "--out", "record.json"];
    let receipt = read(root, &save, true);
    let pin = receipt["sha256"].as_str().unwrap();
    let bytes = fs::read(&path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(read(root, &save, false)["code"], "V001");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let verify = ["evidence", "--verify", "record.json", "--sha256", pin];
    fs::write(root.join("aiv.toml"), PRIVATE).unwrap();
    assert_eq!(read(root, &verify, true)["integrity"], "match");
    fs::write(&path, [bytes.as_slice(), b" "].concat()).unwrap();
    assert_eq!(read(root, &verify, false)["code"], "V002");
    fs::write(&path, vec![b' '; 65537]).unwrap();
    assert_eq!(read(root, &verify, false)["code"], "V002");
}

#[test]
fn a_matching_receipt_does_not_turn_a_failure_into_success() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join("src/main.aivl"), format!("main = {PRIVATE}")).unwrap();
    let receipt = read(
        root,
        &["evidence", "--postgres", PRIVATE, "--out", "error.json"],
        false,
    );
    let text = fs::read_to_string(root.join("error.json")).unwrap();
    assert!(!text.contains(PRIVATE) && !text.contains(root.to_str().unwrap()));
    let failure: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(failure["controls"]["compiler"]["status"], "fail");
    assert!(failure["controls"]["compiler"]["code"].is_string());
    assert_eq!(failure["controls"]["postgres"]["status"], "blocked");
    let checked = read(
        root,
        &[
            "evidence",
            "--verify",
            "error.json",
            "--sha256",
            receipt["sha256"].as_str().unwrap(),
        ],
        false,
    );
    assert_eq!(checked["integrity"], "match");
    assert_eq!(checked["ok"], false);
}

#[cfg(unix)]
#[test]
fn the_record_location_cannot_be_a_symlink() {
    let dir = project();
    let root = dir.path();
    let receipt = read(root, &["evidence", "--out", "record.json"], true);
    std::os::unix::fs::symlink("record.json", root.join("link")).unwrap();
    assert_eq!(
        read(root, &["evidence", "--out", "link"], false)["code"],
        "V001"
    );
    assert_eq!(
        read(
            root,
            &[
                "evidence",
                "--verify",
                "link",
                "--sha256",
                receipt["sha256"].as_str().unwrap()
            ],
            false
        )["code"],
        "V002"
    );
}

#[test]
fn verifier_rejects_mixed_collection_requests() {
    for args in [
        vec!["--verify", "record"],
        vec!["--sha256", "pin"],
        vec![
            "--verify",
            "record",
            "--sha256",
            "pin",
            "--postgres",
            "test",
        ],
        vec!["--verify", "record", "--sha256", "pin", "."],
        vec!["--verify", "record", "--sha256", "pin", "--out", "new"],
    ] {
        let out = Command::new(KIT)
            .arg("evidence")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}

/// Whatever the next build reads is no place for a report.
#[test]
fn a_report_does_not_land_among_the_contracts_or_the_samples() {
    let dir = project();
    let root = dir.path();
    let missing = read(root, &["evidence", "--out", "samples"], false);
    assert_eq!(missing["code"], "V001");
    fs::create_dir(root.join("samples")).unwrap();
    for path in ["contracts/record.json", "contracts/modules/record.json", "samples/record.json", "infra", "samples"] {
        let answer = read(root, &["evidence", "--out", path], false);
        assert_eq!(answer["code"], "V001", "{path}");
    }
}
